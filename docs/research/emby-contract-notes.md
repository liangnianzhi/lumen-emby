# Emby API contract research notes (read-only)

Research date: 2026-12-22. Purpose: contract reference for Lumen. These are notes, not product code. No live Emby server was available; JSON examples below are **schema-derived illustrations**, not captured responses. Every property in the cited DTO schemas is optional (no JSON Schema `required` arrays); clients nevertheless expect the populated fields shown here.

## Sources and version caveat

- **Official current machine contract:** [Emby.SDK `openapi_v3.json`](https://raw.githubusercontent.com/MediaBrowser/Emby.SDK/master/Resources/OpenApi/openapi_v3.json), OpenAPI 3.0.1, title `Emby Server REST API`, `info.version` **4.10.2.0**, 433 paths, 338 component schemas. Swagger 2.0 sibling: `Resources/OpenApi/openapi_v2.json`. SDK tree: https://github.com/MediaBrowser/Emby.SDK/tree/master/Resources/OpenApi .
- **Official older published spec:** https://swagger.emby.media/openapi.json (OpenAPI 3.0.1, title `Emby Server API`, `info.version` **4.1.1.0**, 356 paths, 201 schemas). Useful for fields that persisted; where it differs from 4.10, below follows 4.10.
- **Official narrative docs:** https://dev.emby.media/doc/restapi/index.html ; `/User-Authentication.html` ; `/API-Key-Authentication.html` ; `/Playback-Check-ins.html` ; `/Subtitles.html` (base https://dev.emby.media/doc/restapi/).
- **Official generated SDK sample:** https://raw.githubusercontent.com/MediaBrowser/Emby.SDK/master/SampleCode/RestApi/JavaScript/src/ApiClient.js .
- **Open-source third-party Emby client:** https://raw.githubusercontent.com/DimitarCC/e2-emby-client/main/src/EmbyRestClient.py .
- **Open-source reference only, not Emby truth:** https://github.com/jellyfin/jellyfin/tree/master/Jellyfin.Api/Controllers . Jellyfin uses several different routes, query names and 204 responses. Those are explicitly labelled below as Jellyfin behavior.
- The official 4.10 schemas have no component literally named `SessionInfoDto` or `QueryResult`. Names are `Session.SessionInfo`, `Authentication.AuthenticationResult`, `QueryResult_BaseItemDto`, `MediaInfo.PlaybackInfoResponse` in the old spec and `PlaybackInfoResponse` in 4.10.

## Transport, authentication, errors

- Paths below are relative to the Emby API base, e.g. `http://host:8096/emby/System/Info/Public`. Official REST index says base is `http[s]://host:port/emby/{apipath}`; OpenAPI `servers[0]` is `http://emby.media/emby`. Clients may be configured with a reverse-proxy base URL, so do not hardcode `/emby` inside returned URLs unless that is the request base.
- Request and response bodies can be JSON or XML; official REST index selects them with `Content-Type: application/json` or `application/xml`. All examples here are JSON. Query `reqformat=json` is sent by the third-party Emby client on check-ins.
- Authenticate anonymously with `POST Users/AuthenticateByName`. Header: `X-Emby-Authorization: Emby UserId="", Client="LumenProbe", Device="Web", DeviceId="device-1", Version="1.0.0"`. Official narrative older syntax uses `Authorization: Emby UserId="<guid>", Client="Android", Device="Samsung Galaxy SIII", DeviceId="xxx", Version="1.0.0.0"`. OpenAPI also documents `Authorization` as an accepted name for the client header.
- JSON body: `{"Username":"alice","Pw":"secret"}`. Schema `AuthenticateUserByName` has `Username` and `Pw`, both strings. `POST Users/{Id}/Authenticate` takes `{"Pw":"secret"}`. Official auth docs: 200 is success; failure is any 400/500-range status. OpenAPI declares 200/400/401/403/404/500 for operations generally; these are not all necessarily produced by every route.
- Response `AccessToken` is sent on **every subsequent request** as `X-Emby-Token: <token>` (not the password and not the basic auth header). Official API-key docs allow an API key in the same header or as query `api_key`. Invalid/revoked token gives 401; official auth docs say return to login. `POST Sessions/Logout` revokes the token. `GET Users/Public` is anonymous and used for the login picker; a user `PrimaryImageTag` means `/Users/{Id}/Images/{Type}` exists, and `HasPassword` only controls whether to ask for a password.
- Security declarations on every operation are generated boilerplate (even public/auth routes are marked); do not reject anonymous `System/Info/Public`, `Users/Public`, or login because a global security requirement appears in the document.
- In the tables below “declared” means listed in the 4.10 OpenAPI response map. Successful media/image/subtitle responses only say `200` with `Response content unknown`; exact media type, Range/206/416/HEAD headers and disposition are **not specified there**. OpenAPI schemas also omit required arrays. A tolerant Emby-compatible server should accept absent optional fields and unknown extra query fields.

## 1. AuthenticationResult, UserDto, SessionInfoDto

`Authentication.AuthenticationResult`: `User: UserDto`, `SessionInfo: Session.SessionInfo`, `AccessToken: string`, `ServerId: string`.

```json
{
  "User": {
    "Name": "alice",
    "ServerId": "server-1",
    "ServerName": "Lumen",
    "Id": "a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a",
    "PrimaryImageTag": "usertag",
    "HasPassword": true,
    "HasConfiguredPassword": true,
    "EnableAutoLogin": false,
    "DateCreated": "2026-01-01T00:00:00.0000000Z",
    "LastLoginDate": "2026-12-22T09:00:00.0000000Z",
    "LastActivityDate": "2026-12-22T09:00:00.0000000Z",
    "Policy": {
      "IsAdministrator": true, "IsDisabled": false, "IsHidden": false,
      "EnableMediaPlayback": true, "EnableAudioPlaybackTranscoding": true,
      "EnableVideoPlaybackTranscoding": true, "EnableRemoteAccess": true,
      "EnableContentDownloading": true, "EnabledFolders": ["library-1"]
    },
    "Configuration": {},
    "PrimaryImageAspectRatio": 1.0
  },
  "SessionInfo": {
    "Id": "session-1", "ServerId": "server-1", "UserId": "a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a",
    "UserName": "alice", "Client": "LumenProbe", "DeviceName": "Web", "DeviceId": "device-1",
    "ApplicationVersion": "1.0.0", "RemoteEndPoint": "127.0.0.1",
    "LastActivityDate": "2026-12-22T09:00:00.0000000Z",
    "PlayableMediaTypes": ["Video", "Audio"], "SupportedCommands": [], "SupportsRemoteControl": false,
    "PlayState": { "PositionTicks": 0, "CanSeek": true, "IsPaused": false, "IsMuted": false, "PlayMethod": "DirectPlay", "RepeatMode": "RepeatNone" }
  },
  "AccessToken": "opaque-session-token",
  "ServerId": "server-1"
}
```

**UserDto** (4.10): `Name`, `ServerId`, `ServerName`, `Prefix`, `ConnectUserName`, `DateCreated`, `ConnectLinkType` (old enum `Connect.UserLinkType`), `Id` (string; SDK docs often GUID), `PrimaryImageTag`, `HasPassword`, `HasConfiguredPassword`, `EnableAutoLogin`, `LastLoginDate`, `LastActivityDate`, `Configuration` (`UserConfiguration`), `Policy` (`UserPolicy`), `PrimaryImageAspectRatio`, `UserItemShareLevel`. 4.1 additionally documented `HasConfiguredEasyPassword`, which 4.10 does not. `UserPolicy` booleans include `IsAdministrator`, `IsHidden`, `IsHiddenRemotely`, `IsDisabled`, `EnableUserPreferenceAccess`, `EnableRemoteControlOfOtherUsers`, `EnableSharedDeviceControl`, `EnableRemoteAccess`, `EnableLiveTvManagement`, `EnableLiveTvAccess`, `EnableMediaPlayback`, `EnableAudioPlaybackTranscoding`, `EnableVideoPlaybackTranscoding`, `EnablePlaybackRemuxing`, `EnableContentDeletion`, `EnableContentDownloading`, `EnableSubtitleDownloading`, `EnableSubtitleManagement`, `EnableSyncTranscoding`, `EnableMediaConversion`, `EnableAllDevices`, `EnableAllChannels`, `EnableAllFolders`, `EnablePublicSharing`, `DisablePremiumFeatures`. Arrays include `BlockedTags`, `AccessSchedules`, `BlockedUnratedItems`, `EnableContentDeletionFromFolders`, `EnabledDevices`, `EnabledChannels`, `EnabledFolders`, `BlockedMediaFolders`, `BlockedChannels`, `ExcludedSubFolders`; other fields include `MaxParentalRating` (int32?), `InvalidLoginAttemptCount` (int32), `RemoteClientBitrateLimit` (int32), `AuthenticationProviderId`. All optional.

**Session.SessionInfo** (no `Dto` suffix): `PlayState: PlayerStateInfo`, `AdditionalUsers: SessionUserInfo[]` (`{UserId,UserName,UserInternalId:int64}`), `RemoteEndPoint`, `Protocol`, `PlayableMediaTypes: string[]`, `PlaylistItemId`, `PlaylistIndex:int32`, `PlaylistLength:int32`, `Id`, `ServerId`, `UserId`, `PartyId`, `UserName`, `UserPrimaryImageTag`, `Client`, `LastActivityDate`, `DeviceName`, `DeviceType`, `NowPlayingItem: BaseItemDto`, `InternalDeviceId:int64`, `DeviceId`, `ApplicationVersion`, `AppIconUrl`, `SupportedCommands: string[]`, `TranscodingInfo`, `SupportsRemoteControl`. 4.1 lacked `Protocol`, `PartyId`, `InternalDeviceId`, `PlaylistIndex`, `PlaylistLength`.
**PlayerStateInfo**: `PositionTicks:int64?`, `CanSeek`, `IsPaused`, `IsMuted`, `VolumeLevel:int32?` (official check-in narrative says 0–100), `AudioStreamIndex:int32?`, `SubtitleStreamIndex:int32?`, `MediaSourceId`, `MediaSource: MediaSourceInfo` (4.10), `PlayMethod` enum `Transcode|DirectStream|DirectPlay`, `RepeatMode` enum `RepeatNone|RepeatAll|RepeatOne`, `SleepTimerMode`, `SleepTimerEndTime`, `SubtitleOffset:int32`, `Shuffle`, `PlaybackRate: double`.

## 2. BaseItemDto, MediaSourceInfo, MediaStream

`BaseItemDto` 4.10 has **163 optional properties**; full extraction is in the official schema artifact. Core fields, grouped:

- Identity: `Name`, `OriginalTitle`, `ServerId`, `Id`, `Guid`, `Etag`, `Prefix`, `DateCreated`, `DateModified`, `SortName`, `ForcedSortName`, `PresentationUniqueKey`, `Path`, `Container`, `FileName`, `Size`, `Bitrate`, `MediaType`, `MimeType`, `Type`, `IsFolder`, `ParentId`, `LocationType`.
- Video/audio technical: `VideoCodec`, `AudioCodec`, `AverageFrameRate`, `RealFrameRate`, `Width`, `Height`, `RunTimeTicks`, `MediaStreams`, `MediaSources`, `PartCount`, `Video3DFormat`, `Bitrate`, `Size`.
- Presentation/metadata: `Overview`, `Taglines`, `Genres`, `GenreItems`, `Tags`, `TagItems`, `Studios`, `People`, `ProductionYear`, `PremiereDate`, `EndDate`, `OfficialRating`, `CustomRating`, `CommunityRating`, `CriticRating`, `ProviderIds`, `ProductionLocations`, `ExternalUrls`, `RemoteTrailers`, `Chapters`, `Status`, `AirDays`, `Collections`, `CollectionType`, `DisplayOrder`.
- Hierarchy/counts: `IndexNumber`, `IndexNumberEnd`, `ParentIndexNumber`, `SortIndexNumber`, `SortParentIndexNumber`, `SeriesName`, `SeriesId`, `SeasonId`, `SeasonName`, `SeriesStudio`, `SeriesPrimaryImageTag`, `SeasonCount`, `ChildCount`, `RecursiveItemCount`, `SpecialFeatureCount`, `LocalTrailerCount`, `MovieCount`, `SeriesCount`, `AlbumCount`, `SongCount`, `MusicVideoCount`, `EpisodeTitle`, `ExtraType`.
- User/actions: `UserData: UserItemDataDto`, `CanDelete`, `CanDownload`, `CanEditItems`, `SupportsResume`, `SupportsSync`, `SyncStatus`, `DisplayPreferencesId`, `PlaylistItemId`, `CanManageAccess`, `CanLeaveContent`, `CanMakePublic`.
- Images: `ImageTags` (object map of string tags), `BackdropImageTags` (string[]), `ParentBackdropImageTags`, `PrimaryImageTag`, `PrimaryImageAspectRatio`, `PrimaryImageItemId`, `ParentLogoItemId`, `ParentLogoImageTag`, `ParentBackdropItemId`, `ParentThumbItemId`, `ParentThumbImageTag`, `SeriesPrimaryImageTag`, `AlbumPrimaryImageTag`.
- Music/photo/Live TV: `Artists`, `ArtistItems`, `AlbumArtists`, `AlbumArtist`, `Album`, `AlbumId`, `Composers`, `GameSystem`, `GameSystemId`, `AsSeries`, `ChannelId`, `ChannelName`, `CameraMake`, `CameraModel`, `Software`, `ExposureTime`, `FocalLength`, `ImageOrientation`, `Aperture`, `ShutterSpeed`, `Latitude`, `Longitude`, `Altitude`, `IsoSpeedRating`, plus Live TV fields such as `TimerType`, `Disabled`, `ManagementId`, `TimerId`, `CurrentProgram`, `StartDate`, `ChannelPrimaryImageTag`, `SeriesTimerId`, `ListingsProviderId`, `ListingsChannelId`, `ListingsPath`, `ListingsId`, `ListingsChannelName`, `ListingsChannelNumber`, `AffiliateCallSign`, `Subviews`, `TunerName`, `CompletionPercentage`, `IsRepeat`, `IsNew`. The complete list is authoritative in the OpenAPI artifact.
- `People` entries (`BaseItemPerson`): `Name`, `Id`, `Role`, `Type` (`PersonType`), `PrimaryImageTag`. `GenreItems`, `Studios`, `TagItems`, `Collections` use `NameLongIdPair {Name, Id:int64}`; `Artists`/`AlbumArtists` use `NameIdPair {Name, Id:string}`. `ExternalUrls`: `{Name,Url}`; `RemoteTrailers`: `MediaUrl {Url,Name}`; `Chapters`: `ChapterInfo {StartPositionTicks:int64, Name, ImageTag, MarkerType, ChapterIndex:int32}`.

**UserItemDataDto** (11 optional fields): `Rating:double?`, `PlayedPercentage:double?`, `UnplayedItemCount:int32?`, `PlaybackPositionTicks:int64`, `PlayCount:int32?`, `IsFavorite:bool`, `LastPlayedDate:date-time?`, `Played:bool`, `Key`, `ItemId`, `ServerId`. Example: `{"PlaybackPositionTicks":900000000,"PlayCount":0,"IsFavorite":true,"Played":false,"UnplayedItemCount":0,"Key":"item-1","ItemId":"item-1","ServerId":"server-1"}`.

**MediaSourceInfo** has 49 optional fields. Identity/selection: `Id`, `Path`, `Name`, `SortName`, `ItemId`, `ServerId`, `Container`, `Size:int64?`, `Bitrate:int32?`, `RunTimeTicks:int64?`, `ContainerStartTimeTicks:int64?`, `MimeType`, `TranscodingMimeType`, `DefaultAudioStreamIndex:int32?`, `DefaultSubtitleStreamIndex:int32?`, `MediaStreams: MediaStream[]`. Capabilities: `Protocol` enum `File|Http|Rtmp|Rtsp|Udp|Rtp|Ftp|Mms`, `Type` enum `Default|Grouping|Placeholder`, `IsRemote`, `HasMixedProtocols`, `SupportsTranscoding`, `SupportsDirectStream`, `SupportsDirectPlay`, `IsInfiniteStream`, `SupportsProbing`, `ReadAtNativeFramerate`. URLs: `DirectStreamUrl`, `TranscodingUrl`, `TranscodingSubProtocol`, `TranscodingContainer`, `AddApiKeyToDirectStreamUrl`, `RequiredHttpHeaders` (object). Also `EncoderPath`, `EncoderProtocol`, `ProbePath`, `ProbeProtocol`, `TrancodeLiveStartIndex` (spelling in schema), `WallClockStart`, `RequiresOpening`, `OpenToken`, `RequiresClosing`, `LiveStreamId`, `BufferMs`, `RequiresLooping`, `Video3DFormat`, `Formats:string[]`, `Timestamp`, `AnalyzeDurationMs`.

**MediaStream** has 56 optional fields. Common: `Index:int32` (zero-based for stream selection), `Type` enum `Unknown|Audio|Video|Subtitle|EmbeddedImage|Attachment|Data`, `Codec`, `CodecTag`, `Profile`, `Level`, `Language`, `DisplayTitle`, `DisplayLanguage`, `Title`, `IsDefault`, `IsForced`, `IsExternal`, `IsInterlaced`, `IsAVC`, `IsHearingImpaired`, `BitRate:int32`, `BitDepth`, `Channels`, `ChannelLayout`, `SampleRate`, `Width`, `Height`, `AverageFrameRate`, `RealFrameRate`, `AspectRatio`, `IsAnamorphic`, `PixelFormat`, `RefFrames`, `Rotation`, `TimeBase`, `StreamStartTimeTicks`, `NalLengthSize`, `ColorTransfer`, `ColorPrimaries`, `ColorSpace`, `VideoRange`, `ExtendedVideoType`, `ExtendedVideoSubType`, `ExtendedVideoSubTypeDescription`, `AttachmentSize`, `MimeType`, `Path`, `Protocol`, `Comment`, `Extradata`, `ItemId`, `ServerId`. Subtitle-specific: `DeliveryMethod` enum `Encode|Embed|External|Hls|VideoSideData`, `DeliveryUrl`, `DeliveryFormat`, `IsExternalUrl`, `IsChunkedResponse`, `IsTextSubtitleStream`, `SupportsExternalStream`, `SubtitleLocationType`. `MediaStream.Type` is not `MediaType`.

Compact illustrative item:
```json
{
  "Name": "Example Movie", "ServerId": "server-1", "Id": "item-1", "Etag": "etag-1",
  "DateCreated": "2026-01-01T00:00:00.0000000Z", "Container": "mkv", "SortName": "example movie",
  "PremiereDate": "2020-01-01T00:00:00.0000000Z", "ProductionYear": 2020,
  "Path": "/media/example.mkv", "OfficialRating": "PG", "Overview": "An example.",
  "Genres": ["Drama"], "RunTimeTicks": 72000000000, "Bitrate": 8000000, "Size": 7200000000,
  "ProviderIds": {"Imdb": "tt0000000"}, "IsFolder": false, "ParentId": "library-1",
  "Type": "Movie", "MediaType": "Video", "ImageTags": {"Primary": "tag-primary"},
  "BackdropImageTags": ["tag-backdrop"], "PrimaryImageAspectRatio": 0.6666666666666666,
  "UserData": {"PlaybackPositionTicks": 0, "PlayCount": 0, "IsFavorite": false, "Played": false, "Key": "item-1", "ItemId": "item-1", "ServerId": "server-1"},
  "MediaSources": [{
    "Id": "src-1", "Path": "/media/example.mkv", "Container": "mkv", "Protocol": "File", "Type": "Default",
    "Name": "example", "Size": 7200000000, "Bitrate": 8000000, "RunTimeTicks": 72000000000,
    "SupportsDirectPlay": true, "SupportsDirectStream": true, "SupportsTranscoding": false,
    "DefaultAudioStreamIndex": 1, "DefaultSubtitleStreamIndex": 2,
    "DirectStreamUrl": "/Videos/item-1/stream.mkv?Static=true&MediaSourceId=src-1&PlaySessionId=ps-1&api_key=opaque-session-token",
    "MediaStreams": [
      {"Index": 0, "Type": "Video", "Codec": "h264", "Width": 1920, "Height": 1080, "BitRate": 7000000, "IsDefault": true, "DisplayTitle": "1080p H264"},
      {"Index": 1, "Type": "Audio", "Codec": "aac", "Channels": 2, "SampleRate": 48000, "Language": "eng", "IsDefault": true, "DisplayTitle": "English AAC Stereo"},
      {"Index": 2, "Type": "Subtitle", "Codec": "srt", "Language": "eng", "IsExternal": true, "IsTextSubtitleStream": true, "SupportsExternalStream": true, "DeliveryMethod": "External", "DeliveryFormat": "vtt", "DeliveryUrl": "/Videos/item-1/src-1/Subtitles/2/Stream.vtt", "DisplayTitle": "English SRT"}
    ]
  }],
  "MediaStreams": [{"Index": 0, "Type": "Video", "Codec": "h264"}, {"Index": 1, "Type": "Audio", "Codec": "aac"}]
}
```

For a lightweight direct-play server, return `SupportsDirectPlay:true`, a client-ready `DirectStreamUrl`, and matching streams. The official MediaSource schema allows both top-level `BaseItemDto.MediaStreams` and per-source `MediaSources[].MediaStreams`; populate both consistently when possible. Timestamps in Emby DTOs are ISO-8601 strings, durations/positions are ticks (100 ns; 10,000 ticks per millisecond). No transcoding response headers or HLS contract was investigated here.

## 3. PlaybackInfoResponse

`PlaybackInfoResponse = {MediaSources: MediaSourceInfo[], PlaySessionId: string, ErrorCode: "NotAllowed"|"NoCompatibleStream"|"RateLimitExceeded"}` (all optional). `PlaySessionId` is opaque; clients echo it in stream URLs and check-ins. `ErrorCode` enum is documented; no HTTP status mapping is defined. GET `Items/{Id}/PlaybackInfo` requires query `UserId`, optional other playback selectors in real clients. POST `Items/{Id}/PlaybackInfo` takes optional JSON `PlaybackInfoRequest`: `Id`, `UserId`, `MaxStreamingBitrate`, `StartTimeTicks`, `AudioStreamIndex`, `SubtitleStreamIndex`, `MaxAudioChannels`, `MediaSourceId`, `LiveStreamId`, `DeviceProfile`, `EnableDirectPlay`, `EnableDirectStream`, `EnableTranscoding`, `AllowInterlacedVideoStreamCopy`, `AllowVideoStreamCopy`, `AllowAudioStreamCopy`, `IsPlayback`, `AutoOpenLiveStream`, `CurrentPlaySessionId`. Third-party Emby client sends `POST /emby/Items/{id}/PlaybackInfo?UserId=...&IsPlayback=true&AutoOpenLiveStream=true&AudioStreamIndex=...&SubtitleStreamIndex=...&MediaSourceId=...` without a JSON body; support selectors in either query or body. Example `{"MediaSources":[...as above...],"PlaySessionId":"ps-1"}`. Both methods declare 200.

## 4. Libraries, query results, NextUp/Resume/Latest

`QueryResult_BaseItemDto` has exactly two documented properties: `Items: BaseItemDto[]`, `TotalRecordCount: int32`. Example `{"Items":[<compact item above>],"TotalRecordCount":1}`. Empty result should still be `{"Items":[],"TotalRecordCount":0}`, not `null` or a bare array.

| Method and path | Result | Notes |
|---|---|---|
| GET `Users/{UserId}/Views` | `QueryResult<BaseItemDto>` | 4.10 marks query `IncludeExternalContent:boolean` required, yet the third-party Emby client omits it. Treat it as optional (default false) for tolerance. Views are normally `CollectionFolder` items. |
| GET `Users/{UserId}/Items` | `QueryResult<BaseItemDto>` | UserId path required. Main library listing/search. |
| GET `Users/{UserId}/Items/Resume` | `QueryResult<BaseItemDto>` | 4.10 exposes the same large query surface as Items. Clients add `MediaTypes=Video`, `IncludeItemTypes=...`, `ParentId`, `Fields`, `Limit`. |
| GET `Shows/NextUp` | `QueryResult<BaseItemDto>` | `UserId` query required. Optional `StartIndex`, `Limit`, `Fields`, `SeriesId`, `ParentId`, `EnableImages`, `ImageTypeLimit`, `EnableImageTypes`, `EnableUserData`. |
| GET `Users/{UserId}/Items/Latest` | **`BaseItemDto[]`** | Not enveloped. Query `Limit`, `ParentId`, `Fields`, `IncludeItemTypes`, `MediaTypes`, `IsFolder`, `IsPlayed`, `GroupItems`, `EnableImages`, `ImageTypeLimit`, `EnableImageTypes`, `EnableUserData`. |

All five declare GET 200 plus 400/401/403/404/500. `GET Users/{UserId}/Items/{Id}` returns a single `BaseItemDto` (not requested in detail here).

### Exact `/Users/{UserId}/Items` query parameters in 4.10

Only `UserId` (path) is required; all following are optional query strings unless noted. Numeric types shown for pagination/filtering. Many are real-Emby filters that a minimal server may ignore rather than reject.

Commonly used parameters (all are in the canonical list below): `StartIndex`, `Limit`, `Recursive`, `SearchTerm`, `SortBy`, `SortOrder`, `Fields`, `ParentId`, `IncludeItemTypes`, `ExcludeItemTypes`, `MediaTypes`, `IsFolder`, `IsFavorite`, `IsPlayed`, `Genres`, `Tags`, `Years`, `EnableImages`, `EnableUserData`, `ImageTypeLimit`, `EnableImageTypes`, `Person`, `Studios`, `Ids`, `VideoTypes`, `Containers`, `AudioCodecs`, `VideoCodecs`, `SubtitleCodecs`, `MinOfficialRating`, `MaxOfficialRating`, `NameStartsWith`, `NameLessThan`, `MinPremiereDate`, `MaxPremiereDate`. The canonical list below is the exact schema inventory; do not add guessed names such as `NextUp`, `SeriesId`, `GenreIds`, `IsMissing`, or `IsSpecialFeature` to the Items parameter set.

**Canonical exact spelling list (from schema order, supersedes the grouped paraphrase above if any doubt):** `ArtistType`, `MaxOfficialRating`, `HasThemeSong`, `HasThemeVideo`, `HasSubtitles`, `HasSpecialFeature`, `HasTrailer`, `IsSpecialSeason`, `AdjacentTo`, `StartItemId`, `MinIndexNumber`, `MinStartDate`, `MaxStartDate`, `MinEndDate`, `MaxEndDate`, `MinPlayers`, `MaxPlayers`, `ParentIndexNumber`, `HasParentalRating`, `IsHD`, `IsUnaired`, `MinCommunityRating`, `MinCriticRating`, `AiredDuringSeason`, `MinPremiereDate`, `MinDateLastSaved`, `MinDateLastSavedForUser`, `MaxPremiereDate`, `HasOverview`, `HasImdbId`, `HasTmdbId`, `HasTvdbId`, `ExcludeItemIds`, `StartIndex`, `Limit`, `Recursive`, `SearchTerm`, `SortOrder`, `ParentId`, `Fields`, `ExcludeItemTypes`, `IncludeItemTypes`, `AnyProviderIdEquals`, `Filters`, `IsFavorite`, `IsMovie`, `IsSeries`, `IsFolder`, `IsNews`, `IsKids`, `IsSports`, `IsNew`, `IsPremiere`, `IsNewOrPremiere`, `IsRepeat`, `ProjectToMedia`, `MediaTypes`, `ImageTypes`, `SortBy`, `IsPlayed`, `Genres`, `OfficialRatings`, `Tags`, `ExcludeTags`, `Years`, `EnableImages`, `EnableUserData`, `ImageTypeLimit`, `EnableImageTypes`, `Person`, `PersonIds`, `PersonTypes`, `Studios`, `StudioIds`, `Artists`, `ArtistIds`, `Albums`, `Ids`, `VideoTypes`, `Containers`, `AudioCodecs`, `AudioLayouts`, `VideoCodecs`, `ExtendedVideoTypes`, `SubtitleCodecs`, `Path`, `MinOfficialRating`, `IsLocked`, `IsPlaceHolder`, `HasOfficialRating`, `GroupItemsIntoCollections`, `Is3D`, `SeriesStatus`, `NameStartsWithOrGreater`, `ArtistStartsWithOrGreater`, `AlbumArtistStartsWithOrGreater`, `NameStartsWith`, `NameLessThan`.

Notes: `/Items/Resume` declares this exact same list plus required path `UserId`; do not assume it only accepts a handful of fields. The third-party Emby client also sends `EnableTotalRecordCount=false` (not in this 4.10 list) and `DisableFirstEpisode=false`, `EnableResumable=false`, `EnableRewatching=false` to NextUp (also not in the list), so unknown query parameters should be ignored. In the reference Jellyfin Items controller, filters are comma-delimited and documented options include `IsFolder`, `IsNotFolder`, `IsUnplayed`, `IsPlayed`, `IsFavorite`, `IsResumable`, `Likes`, `Dislikes`; `GetResumeItems` sets `IsResumable=true`. The official OpenAPI does not define list inclusion, sort order, or semantics beyond parameter names/types.

**Edge semantics (not contractual in OpenAPI):** Open-source Jellyfin reference treats Resume as unwatched items with a positive resumable playback position; played items should disappear. NextUp is conventionally the next unwatched episode for a series, with first-episode/resumable/rewatching toggles; SeriesId/ParentId restrict scope. Latest returns newest additions as a bare array, with ParentId scoping and GroupItems controlling grouping (e.g. one entry per series). These are expected client behaviours / Jellyfin reference observations, not verified against a live Emby 4.10.2 server. For Lumen, basic deterministic behaviour is defensible: resume = `PlaybackPositionTicks > 0 && !Played`; NextUp = next sequential unwatched episode; Latest = newest items sorted by DateCreated descending, grouped when GroupItems=true.

## 5. Playback check-ins and sessions

`GET Sessions` returns `Session.SessionInfo[]` (bare array, 200), optional query `ControllableByUserId`, `DeviceId`, `Id`. Example `[{"Id":"session-1","ServerId":"server-1","UserId":"a1...","UserName":"alice","Client":"LumenProbe","DeviceName":"Web","DeviceId":"device-1","PlayState":{"PositionTicks":900000000,"CanSeek":true,"IsPaused":true,"IsMuted":false,"VolumeLevel":100,"AudioStreamIndex":1,"SubtitleStreamIndex":2,"MediaSourceId":"src-1","PlayMethod":"DirectPlay","RepeatMode":"RepeatNone"},"NowPlayingItem":<compact item>}]`. Omit NowPlayingItem or PlayState for idle sessions.

### POST `Sessions/Playing` (start)

Request body schema `PlaybackStartInfo` (all optional, JSON or XML). Example: `{"ItemId":"item-1","MediaSourceId":"src-1","PlaySessionId":"ps-1","PositionTicks":0,"CanSeek":true,"IsPaused":false,"IsMuted":false,"VolumeLevel":100,"PlayMethod":"DirectPlay","RepeatMode":"RepeatNone","PlaybackRate":1.0,"AudioStreamIndex":1,"SubtitleStreamIndex":2,"PlaylistIndex":0,"PlaylistLength":1}`. Shared start/progress fields: `CanSeek`, `NowPlayingQueue: QueueItem[]`, `PlaylistItemId`, `SessionId`, `AudioStreamIndex:int32?`, `SubtitleStreamIndex:int32?`, `IsPaused`, `PlaylistIndex`, `PlaylistLength`, `IsMuted`, `RunTimeTicks:int64?`, `PlaybackStartTimeTicks:int64?`, `VolumeLevel:int32?`, `Brightness:int32?`, `AspectRatio`, `EventName`, `PlayMethod`, `RepeatMode`, `SleepTimerMode`, `SleepTimerEndTime`, `Shuffle`, `SubtitleOffset`, `PlaybackRate`, `PlaylistItemIds:string[]`, `PlaySessionId`, `ItemId`, `LiveStreamId`, `MediaSourceId`, `Item: BaseItemDto`, `PositionTicks:int64?`. For a library item clients normally send `ItemId`, not `Item`. The older official check-ins narrative describes external/non-library `Item` with `Name`, `MediaType` (`Audio|Video|Book|Game`), `Type` (`Movie|Episode|Trailer|Video|Audio|Book|Game`), optional `RunTimeTicks`, `PremiereDate`, `ProductionYear`, `IndexNumber`, `IndexNumberEnd`, `ParentIndexNumber`, `SeriesName`, `Album`, `Artists[]`. That narrative also lists `QueueableMediaTypes:string[]`, which is absent from the 4.10 `PlaybackStartInfo` schema; accept it harmlessly.

### POST `Sessions/Playing/Progress`

Body `PlaybackProgressInfo`, same fields as start plus `EventName`. The exact 4.10 `EventName` enum is `TimeUpdate`, `Pause`, `Unpause`, `VolumeChange`, `RepeatModeChange`, `AudioTrackChange`, `SubtitleTrackChange`, `PlaylistItemMove`, `PlaylistItemRemove`, `PlaylistItemAdd`, `QualityChange`, `StateChange`, `SubtitleOffsetChange`, `PlaybackRateChange`, `ShuffleChange`, `SleepTimerChange`. (`SleepTimerEndTime` is a separate timestamp field, not an EventName.) Example `{"ItemId":"item-1","MediaSourceId":"src-1","PlaySessionId":"ps-1","EventName":"TimeUpdate","PositionTicks":900000000,"IsPaused":false,"IsMuted":false,"VolumeLevel":100,"PlayMethod":"DirectPlay","PlaybackRate":1.0,"AudioStreamIndex":1,"SubtitleStreamIndex":2}`. Official narrative: report every 10 seconds and immediately after user interaction (pause/unpause etc); the server advances progress each second between reports. Jellyfin reference accepts `EventName` as enum including `Stop`? Its controller may special-case it; official 4.10 enum above does not list Stop. The third-party Emby client sends `EventName: "Stop"` on progress before calling the Stopped endpoint, even though the 4.10 enum does not list `Stop`; accept unknown EventName values as harmless progress updates rather than failing.

### POST `Sessions/Playing/Stopped`

Body `PlaybackStopInfo` (smaller than start/progress): `NowPlayingQueue: QueueItem[]`, `PlaylistItemId`, `PlaylistIndex`, `PlaylistLength`, `SessionId`, `IsAutomated:bool`, `Failed:bool`, `NextMediaType`, `PlaySessionId`, `ItemId`, `LiveStreamId`, `MediaSourceId`, `Item:BaseItemDto`, `PositionTicks:int64?`. Example `{"ItemId":"item-1","MediaSourceId":"src-1","PlaySessionId":"ps-1","PositionTicks":900000000,"Failed":false}`. Older narrative says stop body is identical to start; third-party Emby client actually sends `ItemId`, `MediaSourceId`, `PlaySessionId`, `PositionTicks`, `IsPaused:true`, `PlaybackRate:1` (last two not in the 4.10 stop schema). Accept extras and use `PositionTicks` to update resume state.

All three check-in methods declare only 200 success and no response schema; `400/401/403/404/500` also declared. Jellyfin returns 204 NoContent for these and Ping. Safest Emby target: 200 or 204 with empty body, client must accept either; third-party code commonly accepts both for writes. `POST Sessions/Playing/Ping` has optional query `PlaySessionId`; `POST Sessions/Logout` no body. `POST Sessions/Capabilities` query `Id` required, optional `PlayableMediaTypes`, `SupportedCommands`, `SupportsMediaControl`, `SupportsSync`; `/Capabilities/Full` query `Id` required and body `PlayClientCapabilitiesDto` fields `PlayableMediaTypes`, `SupportedCommands`, `SupportsMediaControl`, `PushToken`, `PushTokenType`, `SupportsSync`, `DeviceProfile`, `IconUrl`, `AppId`. Optional WebSocket progress message: `{"MessageType":"ReportPlaybackProgress","Data":{...same as progress body...}}`.

## 6. Favorites, played state, ratings

| Method | Path | Contract |
|---|---|---|
| POST | `Users/{UserId}/FavoriteItems/{Id}` | mark favorite, 200 `UserItemDataDto` |
| DELETE | `Users/{UserId}/FavoriteItems/{Id}` | unmark favorite, 200 `UserItemDataDto` |
| POST | `Users/{UserId}/PlayedItems/{Id}` | mark played; optional query `DatePlayed`; 200 `UserItemDataDto` |
| DELETE | `Users/{UserId}/PlayedItems/{Id}` | unmark played; 200 `UserItemDataDto` |
| POST | `Users/{UserId}/FavoriteItems/{Id}/Delete` | compatibility alias for unmark favorite, 200 DTO |
| POST | `Users/{UserId}/PlayedItems/{Id}/Delete` | compatibility alias for unmark played, 200 DTO |

Third-party Emby client uses POST for favorite/played and POST `.../PlayedItems/{id}/Delete` for unplayed; Jellyfin reference uses DELETE and returns 200 `UserItemDataDto`, 404 if user/item missing. It updates state before returning. Example after POST favorite: `{"PlaybackPositionTicks":0,"PlayCount":2,"IsFavorite":true,"Played":true,"Key":"item-1","ItemId":"item-1","ServerId":"server-1"}`. Played state is per-user and should be reflected in `UserData.Played`, `PlayCount`, `LastPlayedDate`; favorite in `UserData.IsFavorite`. `PlaybackPositionTicks` should reset to 0 when marking played/unplayed for resume consistency. OpenAPI does not state idempotence; making repeat POST/DELETE safe is recommended.

Also documented: POST/DELETE `Users/{UserId}/Items/{Id}/Rating` with required query `Likes:boolean`, and POST `.../Rating/Delete`; all return 200 `UserItemDataDto`. POST `Users/{UserId}/PlayingItems/{Id}` requires query `MediaSourceId` and returns 200 empty (optional `CanSeek`, `AudioStreamIndex`, `SubtitleStreamIndex`, `PlayMethod`, `LiveStreamId`, `PlaySessionId`). DELETE same requires `MediaSourceId` and `NextMediaType`, optional `PositionTicks`, `LiveStreamId`, `PlaySessionId`; 200 empty. Progress POST `Users/{UserId}/PlayingItems/{Id}/Progress` requires `MediaSourceId`, optional playback query fields; 200 empty. These are alternate per-user routes to the session check-ins.

## 7. DisplayPreferences and system information

`DisplayPreferences = {Id:string, SortBy:string, CustomPrefs: object<string,string>, SortOrder: "Ascending"|"Descending", Client:string}` (all optional; `SortOrder` is the `SortOrder` enum). Example `{"Id":"usersettings","SortBy":"SortName","SortOrder":"Ascending","Client":"LumenProbe","CustomPrefs":{"theme":"dark"}}`. `GET DisplayPreferences/{Id}` requires query `UserId` and `Client`, returns 200 DisplayPreferences. `POST DisplayPreferences/{DisplayPreferencesId}` requires query `UserId` only in the spec and JSON body DisplayPreferences, returns 200 empty (declared; Jellyfin returns 204). Typical Id is `usersettings`; third-party client reads `/emby/UserSettings/{uid}` for older Emby or Jellyfin `DisplayPreferences/usersettings?userid=...&client=...`, neither of which is the main 4.10 route. Implement the main GET/POST; optional alias for older clients. Jellyfin returns defaults when missing and upserts/merges prefs on POST; official OpenAPI does not state default/merge semantics.

`GET System/Info/Public` is anonymous and returns `PublicSystemInfo`: `LocalAddress`, `LocalAddresses:string[]`, `WanAddress`, `RemoteAddresses:string[]`, `ServerName`, `Version`, `Id`. Example `{"LocalAddress":"http://127.0.0.1:8096","LocalAddresses":["http://127.0.0.1:8096"],"WanAddress":"http://127.0.0.1:8096","RemoteAddresses":[],"ServerName":"Lumen","Version":"4.10.2.0","Id":"server-1"}`. Version string should be Emby-compatible; no specific value is mandated by the schema.

`GET System/Info` returns `SystemInfo` (authenticated; admin in a real server): all PublicSystemInfo fields plus `SystemUpdateLevel` (enum `PackageVersionClass`), `OperatingSystemDisplayName`, `PackageName`, `HasPendingRestart`, `IsShuttingDown`, `HasImageEnhancers`, `OperatingSystem`, `SupportsLibraryMonitor`, `SupportsLocalPortConfiguration`, `SupportsWakeServer`, `WebSocketPortNumber:int32`, `CompletedInstallations:InstallationInfo[]`, `CanSelfRestart`, `CanSelfUpdate`, `CanLaunchWebBrowser`, `ProgramDataPath`, `ItemsByNamePath`, `CachePath`, `LogPath`, `InternalMetadataPath`, `TranscodingTempPath`, `HttpServerPortNumber:int32`, `SupportsHttps`, `HttpsPortNumber:int32`, `HasUpdateAvailable`, `SupportsAutoRunAtStartup`, `HardwareAccelerationRequiresPremiere`, `WakeOnLanInfo[]`, `IsInMaintenanceMode`. All optional. Example `{"LocalAddress":"http://127.0.0.1:8096","LocalAddresses":["http://127.0.0.1:8096"],"WanAddress":"http://127.0.0.1:8096","RemoteAddresses":[],"ServerName":"Lumen","Version":"4.10.2.0","Id":"server-1","OperatingSystem":"Linux","OperatingSystemDisplayName":"Linux","HasPendingRestart":false,"IsShuttingDown":false,"HttpServerPortNumber":8096,"SupportsHttps":false,"HttpsPortNumber":8920,"CanSelfRestart":false,"CanSelfUpdate":false,"CanLaunchWebBrowser":false,"HasUpdateAvailable":false,"IsInMaintenanceMode":false}`. Both system routes declare 200 plus generic errors.

## 8. Images, downloads, streams, subtitles

### Images

- GET (and HEAD where noted) `Items/{Id}/Images/{Type}` returns binary, 200 declared, content unknown. Optional query: `Index:int32`, `MaxWidth:int32`, `MaxHeight:int32`, `Width:int32`, `Height:int32`, `Quality:int32`, `Tag:string`, `CropWhitespace:bool`, `EnableImageEnhancers:bool`, `Format:string`, `BackgroundColor`, `ForegroundLayer`, `AutoOrient:bool`, `KeepAnimation:bool`. `Type` is e.g. `Primary`, `Backdrop`, `Logo`, `Thumb`, `Banner`, `Art`, `Disc`, `Box`, `Screenshot`, `Menu`, `Chapter`, `BoxRear`, `Profile`; schema leaves path Type unconstrained.
- GET/HEAD `Items/{Id}/Images/{Type}/{Index}` is the indexed variant (index path int32) with same resizing query parameters. The official 4.10 extended route is exactly `Items/{Id}/Images/{Type}/{Index}/{Tag}/{Format}/{MaxWidth}/{MaxHeight}/{PercentPlayed}/{UnPlayedCount}` (capital `P` in `UnPlayedCount`; GET and HEAD, all path segments required; `PercentPlayed` and `UnPlayedCount` are int32; `Width`, `Height`, `Quality`, `CropWhitespace`, `EnableImageEnhancers`, `BackgroundColor`, `ForegroundLayer`, `AutoOrient`, `KeepAnimation` are optional query). Earlier shorthand spellings are common in clients.
- `GET Items/{Id}/Images` returns metadata about images (declared 200; exact DTO not inspected), not binary. Third-party Emby client fetches `/emby/Items/{id}/Images/Primary?quality=85&format=jpg&MaxWidth=W&MaxHeight=H`, logo `/Items/{id}/Images/{Type}?tag={tag}&quality=60&format={fmt}`, user avatar `/Users/{uid}/Images/Primary?tag=...&quality=90&format=png`. It expects `ImageTags` and `BackdropImageTags` in item DTOs. `Tag` can be ignored or validated for cache busting; unknown image type/index/tag should be 404 in practice.
- User images: GET/HEAD `Users/{Id}/Images/{Type}` and `Users/{Id}/Images/{Type}/{Index}`; POST uploads (spec summary says image must be base64 encoded); DELETE deletes. Item image writes: POST same image path uploads; DELETE same deletes; compatibility POST `Items/{Id}/Images/{Type}/Delete` and `.../{Index}/Delete`; POST `.../{Index}/Index` updates index. These declare 200, not Jellyfin 204. For a read-only Lumen server only GET/HEAD are required. Return real image bytes with image MIME; `Quality` and resize params may be ignored only if serving original bytes is acceptable. Spec does not define formats, resizing failures, ETag, 304, or exact MIME.

### Download and file

`GET Items/{Id}/Download` — summary “Downloads item media”; path `Id` only; declares 200 binary/unknown plus generic errors. `GET Items/{Id}/File` — summary “Gets the original file of an item”; same declarations. Neither schema defines Content-Disposition, filename, range, or MIME. Conventional distinction: Download sends attachment disposition, File serves original bytes; for direct play a media file is fine. Third-party clients use stream URLs for playback rather than Download.

### Video and audio streams

All four families have GET and HEAD: `Videos/{Id}/stream` with **required query `Container`**; `Videos/{Id}/stream.{Container}` with required path `Container`; `Audio/{Id}/stream` with required query `Container`; `Audio/{Id}/stream.{Container}` with required path `Container`. Also documented `Videos/{Id}/{StreamFileName}` and `Audio/{Id}/{StreamFileName}` with required query `Container`. Path Id required. Declared responses 200 with content unknown, plus 400/401/403/404/500 (older 4.1 says 200/400/404/5XX).
Query parameters on these routes: `DeviceProfileId`, `DeviceId`, `AudioCodec`, `EnableAutoStreamCopy`, `AudioSampleRate:int32`, `AudioBitRate:int32`, `AudioChannels:int32`, `MaxAudioChannels:int32`, `Static:bool`, `CopyTimestamps:bool`, `StartTimeTicks:int64`, `Width:int32`, `Height:int32`, `MaxWidth:int32`, `MaxHeight:int32`, `VideoBitRate:int32`, `SubtitleStreamIndex:int32`, `SubtitleMethod` (enum), `MaxVideoBitDepth:int32`, `VideoCodec`, `AudioStreamIndex:int32`, `VideoStreamIndex:int32`. Some media routes list all including video params on audio; ignore irrelevant ones.
Official parameter descriptions: `EnableAutoStreamCopy` default true (copy if requested parameters match source); `Static=true` streams original file without encoding (use no extension or original extension); `CopyTimestamps` default false; omitted codec/rate/channel/bitrate lets encoder defaults or auto-selection from extension apply; omitted `SubtitleStreamIndex` means no subtitles; omitted `AudioStreamIndex`/`VideoStreamIndex` selects first matching stream. Real Emby-generated URLs and clients also send `MediaSourceId`, `PlaySessionId`, `Tag`, `DeviceId`, `api_key` and may send `SubtitleMethod` etc. `MediaSourceId`/`PlaySessionId` are absent from the stream OpenAPI parameter list but are essential in practice for selecting a source/session; accept them as optional and ignore unknown extras. A static direct URL can be `/emby/Videos/{itemId}/stream.{ext}?Static=true&MediaSourceId={sourceId}&PlaySessionId={playSessionId}&api_key={token}`. `DirectStreamUrl` should be directly usable by the client; relative URLs resolved against server base are conventional.
**Transport gap:** official OpenAPI says no MIME, Accept-Ranges, Content-Range, Content-Length, Content-Disposition, status 206/416/304, or CORS contract for stream routes. For playable media, return original bytes, correct `Content-Type` based on container/codec, `Accept-Ranges: bytes`, and honor `Range` (206 partial with `Content-Range`; 416 unsatisfiable). This is practical HTTP compatibility and matches Jellyfin file results, not a quoted Emby spec guarantee. HEAD should return same headers without body. Do not pretend transcoding: advertise direct play only.

### Subtitles and attachments

- GET/HEAD `Videos/{Id}/{MediaSourceId}/Subtitles/{Index}/Stream.{Format}` and aliases `Items/{Id}/{MediaSourceId}/Subtitles/{Index}/Stream.{Format}`. Path Id, MediaSourceId, Index:int32, Format required; optional query `StartPositionTicks:int64`, `EndPositionTicks:int64`, `CopyTimestamps:bool`. Also GET/HEAD path variant with `/{StartPositionTicks}` inserted before `Stream.{Format}`: `Videos/{Id}/{MediaSourceId}/Subtitles/{Index}/{StartPositionTicks}/Stream.{Format}` and Items alias. Declared 200 binary unknown plus 400/401/403/404/500.
- Official subtitles narrative: examples `.srt` and `.vtt`; when `MediaStream.IsTextSubtitleStream` is true it can be downloaded in either format; `StartPositionTicks` offsets output. Image-based subtitles (e.g. PGS/VobSub) cannot be converted to SRT/VTT; return 404/400 rather than bogus text. Recommended response MIME: `text/vtt; charset=utf-8` for vtt and `application/x-subrip; charset=utf-8` for srt (these MIME values are practical, not declared by Emby OpenAPI). UTF-8 output is required for text clients. Offset semantics mean timestamps in output shifted by start offset; CopyTimestamps retains original timestamps. EndPositionTicks bounds output.
- Subtitle `MediaStream` selection fields: `DeliveryMethod` (`Encode|Embed|External|Hls|VideoSideData`), `DeliveryUrl`, `DeliveryFormat`, `IsExternal`, `SupportsExternalStream`, `IsTextSubtitleStream`. External text subtitle should advertise `DeliveryMethod:"External"`, `IsExternal:true`, `IsTextSubtitleStream:true`, `SupportsExternalStream:true`, `DeliveryFormat:"vtt"` or `"srt"`, and a ready `DeliveryUrl`. Community/client evidence: external subtitle selection needs `DeliveryUrl`; embedded text subtitle can be advertised as Encode/Embed as appropriate, but Lumen need only expose external sidecar files. Subtitle `Index` is the MediaStream.Index, not an ordinal among subtitle streams. `GET Providers/Subtitles/Subtitles/{Id}` is a separate provider binary route (not local sidecars). Attachments/fonts: GET `Videos/{Id}/{MediaSourceId}/Attachments/{Index}/Stream` binary; optional `Videos/{Id}/{MediaSourceId}/Attachments/{Index}` etc. Not central to minimal playback.

## 9. Implementation-priority summary for Lumen

1. Anonymous `GET System/Info/Public`; `POST Users/AuthenticateByName` with header parsing; return realistic AuthenticationResult with User.Id, AccessToken, SessionInfo. Enforce `X-Emby-Token` on protected routes and `api_key` query for media URLs. 2. `GET Users/{id}/Views`, `/Items`, `/Items/Resume`, `/Shows/NextUp`, `/Items/Latest` with QueryResult envelope except Latest bare array. 3. Rich BaseItemDto with UserData, ImageTags, MediaSources and MediaStreams; GET+POST PlaybackInfo returning PlaySessionId. 4. Check-ins update in-memory sessions; GET Sessions array. 5. Favorites/played update UserData and return UserItemDataDto. 6. Binary images/streams/download/subtitles. 7. DisplayPreferences and System/Info.

## 10. Uncertainties / unverified runtime details

- No live Emby server or captured response. Success status 204 vs 200 for writes/check-ins in real Emby was not directly observed; 4.10 OpenAPI declares 200. Third-party code accepts both for several writes.
- Exact JSON property omission/null conventions, GUID format requirements, auth failure body, token expiry, and real error payloads are not specified in these schemas.
- Exact NextUp/Resume/Latest inclusion and sort tie-breakers are server implementation semantics, not OpenAPI contract; stated behaviours are conventional/Jellyfin-reference.
- Stream Range/206/416, Content-Disposition, image format negotiation/resizing, and subtitle MIME are not in OpenAPI; recommendations above are HTTP/client-compatibility guidance, explicitly marked non-contractual.
- The official 4.10 schema is newer than the old published swagger, but is still generated model documentation; some third-party requests include query fields not in it. Be liberal in accepted query/body extras.
