use crate::error::{AppError, AppResult};
use crate::util::stable_id;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use tokio::process::{Child, Command};
use tokio::sync::Mutex;

/// Options that influence the generated HLS rendition. Direct play never depends on these.
#[derive(Debug, Clone)]
pub struct TranscodeOptions {
    pub start_ticks: i64,
    pub audio_index: Option<i64>,
    pub max_bitrate: i64,
}

impl Default for TranscodeOptions {
    fn default() -> Self {
        Self { start_ticks: 0, audio_index: None, max_bitrate: 8_000_000 }
    }
}

pub struct TranscodeJob {
    pub id: String,
    pub item_id: String,
    pub dir: PathBuf,
    pub playlist: PathBuf,
    pub log_path: PathBuf,
    pub created_at: u64,
    last_access: AtomicU64,
    child: Mutex<Option<Child>>,
}

impl TranscodeJob {
    pub fn touch(&self) {
        self.last_access.store(crate::timeutil::now_unix_ms() as u64, Ordering::Relaxed);
    }
    fn last_access(&self) -> u64 {
        self.last_access.load(Ordering::Relaxed)
    }
    pub fn playlist_ready(&self) -> bool {
        std::fs::metadata(&self.playlist).map(|m| m.len() > 0).unwrap_or(false)
    }
}

/// Manages a small bounded pool of on-demand ffmpeg HLS jobs. Without ffmpeg, enabled() is false.
pub struct TranscodeManager {
    ffmpeg: Option<PathBuf>,
    work_root: PathBuf,
    max_jobs: usize,
    idle_secs: u64,
    jobs: Mutex<HashMap<String, Arc<TranscodeJob>>>,
}

impl TranscodeManager {
    pub fn new(config: &crate::config::Config) -> Self {
        let work_root = config.data_dir.join("transcode");
        let _ = std::fs::remove_dir_all(&work_root);
        let _ = std::fs::create_dir_all(&work_root);
        Self {
            ffmpeg: config.ffmpeg.clone(),
            work_root,
            max_jobs: config.max_transcodes.max(1),
            idle_secs: config.transcode_idle_secs.max(5),
            jobs: Mutex::new(HashMap::new()),
        }
    }

    pub fn enabled(&self) -> bool {
        self.ffmpeg.is_some()
    }

    pub async fn get_job(&self, id: &str) -> Option<Arc<TranscodeJob>> {
        let job = self.jobs.lock().await.get(id).cloned();
        if let Some(j) = &job { j.touch(); }
        job
    }

    /// Kill and remove jobs that have not been touched within the idle window.
    async fn sweep(&self) {
        let now = crate::timeutil::now_unix_ms() as u64;
        let idle_ms = self.idle_secs.saturating_mul(1000);
        let mut stale: Vec<Arc<TranscodeJob>> = Vec::new();
        {
            let mut jobs = self.jobs.lock().await;
            let ids: Vec<String> = jobs.iter().filter(|(_, j)| now.saturating_sub(j.last_access()) > idle_ms).map(|(id, _)| id.clone()).collect();
            for id in ids {
                if let Some(j) = jobs.remove(&id) { stale.push(j); }
            }
        }
        for job in stale {
            if let Some(mut child) = job.child.lock().await.take() {
                let _ = child.start_kill();
                let _ = child.wait().await;
            }
            let _ = std::fs::remove_dir_all(&job.dir);
            log::info!("Stopped idle transcode job {}", job.id);
        }
    }

    /// Start (or reuse) a VOD HLS transcode for a video item.
    pub async fn start(&self, item_id: &str, input: &Path, opts: &TranscodeOptions) -> AppResult<Arc<TranscodeJob>> {
        let ffmpeg = self.ffmpeg.clone().ok_or_else(|| AppError::Unavailable("Transcoding is not enabled on this server".into()))?;
        if !input.is_file() {
            return Err(AppError::NotFound("Media file is unavailable".into()));
        }
        self.sweep().await;
        let key = format!("{}:{}:{}:{}", item_id, opts.start_ticks, opts.audio_index.unwrap_or(-1), opts.max_bitrate);
        let job_id = stable_id(&["hls", &key]);
        // Keep the lock from capacity check through insertion so concurrent requests cannot
        // oversubscribe the pool. Completed jobs stay available for replay until their slot is
        // actually needed; then the least-recently-used finished job is recycled.
        let mut jobs = self.jobs.lock().await;
        if let Some(existing) = jobs.get(&job_id) {
            existing.touch();
            return Ok(existing.clone());
        }
        if jobs.len() >= self.max_jobs {
            let mut finished: Vec<(u64, String)> = Vec::new();
            for (id, job) in jobs.iter() {
                if let Ok(mut guard) = job.child.try_lock() {
                    let done = match guard.as_mut() {
                        Some(child) => matches!(child.try_wait(), Ok(Some(_))),
                        None => true,
                    };
                    if done { finished.push((job.last_access(), id.clone())); }
                }
            }
            finished.sort_by_key(|(accessed, _)| *accessed);
            for (_, id) in finished {
                if jobs.len() < self.max_jobs { break; }
                if let Some(job) = jobs.remove(&id) {
                    let _ = std::fs::remove_dir_all(&job.dir);
                    log::info!("Recycled finished transcode job {} for a new request", job.id);
                }
            }
            if jobs.len() >= self.max_jobs {
                return Err(AppError::Unavailable("All transcode slots are busy; try again shortly".into()));
            }
        }
        let dir = self.work_root.join(&job_id);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).map_err(|e| AppError::Internal(format!("Cannot create transcode directory: {e}")))?;
        let playlist = dir.join("main.m3u8");
        let log_path = dir.join("ffmpeg.log");
        let log = std::fs::File::create(&log_path).map_err(|e| AppError::Internal(format!("Cannot create transcode log: {e}")))?;
        let log_err = log.try_clone().map_err(|e| AppError::Internal(format!("Cannot clone log handle: {e}")))?;
        let segment_pattern = dir.join("seg_%06d.ts");
        let bitrate = opts.max_bitrate.clamp(400_000, 60_000_000);
        let video_bitrate = (bitrate * 82 / 100).max(300_000);
        let mut cmd = Command::new(&ffmpeg);
        cmd.arg("-hide_banner").arg("-loglevel").arg("warning").arg("-nostdin").arg("-y");
        // Input seeking is fast (keyframe seek) and produces an HLS playlist whose timeline
        // starts at the requested resume point. ffmpeg accepts fractional seconds.
        let start_ticks = opts.start_ticks.max(0);
        if start_ticks > 0 {
            cmd.arg("-ss").arg(format!("{:.6}", start_ticks as f64 / 10_000_000.0));
        }
        cmd.arg("-i").arg(input);
        cmd.arg("-map").arg("0:v:0?");
        // `audio_index` is the absolute stream index reported by ffprobe. Selecting `0:a:0`
        // would silently ignore a client's chosen language track on multi-audio files.
        match opts.audio_index.filter(|i| *i >= 0) {
            Some(idx) => { cmd.arg("-map").arg(format!("0:{idx}?")); }
            None => { cmd.arg("-map").arg("0:a:0?"); }
        }
        cmd.arg("-c:v").arg("libx264").arg("-preset").arg("veryfast").arg("-crf").arg("23").arg("-pix_fmt").arg("yuv420p");
        cmd.arg("-maxrate").arg(video_bitrate.to_string()).arg("-bufsize").arg((video_bitrate * 2).to_string());
        cmd.arg("-profile:v").arg("high").arg("-level").arg("4.1");
        cmd.arg("-c:a").arg("aac").arg("-b:a").arg("160k").arg("-ac").arg("2");
        cmd.arg("-f").arg("hls").arg("-hls_time").arg("4").arg("-hls_list_size").arg("0");
        cmd.arg("-hls_playlist_type").arg("event").arg("-hls_flags").arg("independent_segments");
        cmd.arg("-hls_segment_filename").arg(&segment_pattern).arg(&playlist);
        cmd.stdin(Stdio::null()).stdout(Stdio::from(log)).stderr(Stdio::from(log_err));
        let child = cmd.spawn().map_err(|e| AppError::Unavailable(format!("Unable to start ffmpeg: {e}")))?;
        let now = crate::timeutil::now_unix_ms() as u64;
        let job = Arc::new(TranscodeJob {
            id: job_id.clone(),
            item_id: item_id.to_string(),
            dir,
            playlist,
            log_path,
            created_at: now,
            last_access: AtomicU64::new(now),
            child: Mutex::new(Some(child)),
        });
        jobs.insert(job_id.clone(), job.clone());
        drop(jobs);
        log::info!("Started HLS transcode job {} for item {}", job.id, item_id);
        Ok(job)
    }

    /// Wait until ffmpeg has produced a non-empty playlist, or the timeout elapses.
    pub async fn wait_for_playlist(&self, job: &Arc<TranscodeJob>, timeout_ms: u64) -> bool {
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_millis(timeout_ms);
        loop {
            job.touch();
            if job.playlist_ready() { return true; }
            {
                let mut guard = job.child.lock().await;
                if let Some(child) = guard.as_mut() {
                    if let Ok(Some(status)) = child.try_wait() {
                        if !status.success() {
                            log::warn!("ffmpeg job {} exited with {status}; see {}", job.id, job.log_path.display());
                            return false;
                        }
                    }
                }
            }
            if tokio::time::Instant::now() >= deadline { return false; }
            tokio::time::sleep(std::time::Duration::from_millis(120)).await;
        }
    }

    pub async fn shutdown(&self) {
        let jobs: Vec<Arc<TranscodeJob>> = self.jobs.lock().await.drain().map(|(_, j)| j).collect();
        for job in jobs {
            if let Some(mut child) = job.child.lock().await.take() {
                let _ = child.start_kill();
                let _ = child.wait().await;
            }
            let _ = std::fs::remove_dir_all(&job.dir);
        }
    }
}