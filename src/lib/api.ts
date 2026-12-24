import { invoke } from "@tauri-apps/api/core";
import type { ProjectSummary } from "./store";
export type { ProjectSummary };

export const api = {
  listProjects: () => invoke<ProjectSummary[]>("list_projects"),
  createProject: (input: { name: string; artistName?: string }) =>
    invoke<ProjectSummary>("create_project", { name: input.name, artistName: input.artistName ?? null }),
  getProject: (id: string) => invoke<ProjectDetail>("get_project", { id }),
  updateProject: (id: string, input: { name: string; artistName: string | null; description: string | null }) =>
    invoke<void>("update_project", { id, name: input.name, artistName: input.artistName, description: input.description }),
  deleteProject: (id: string) => invoke<void>("delete_project", { id }),
  importAudioFile: (input: { projectId: string; sourcePath: string; copyIntoProject: boolean }) =>
    invoke<AudioSource>("import_audio_file", { projectId: input.projectId, sourcePath: input.sourcePath, copyIntoProject: input.copyIntoProject }),
  listAudioSources: (projectId: string) => invoke<AudioSource[]>("list_audio_sources", { projectId }),
  deleteAudioSource: (id: string) => invoke<void>("delete_audio_source", { id }),
  createAudioVariant: (input: { projectId: string; sourceAudioId: string; label: string; speedRatio: number; preservePitch: boolean }) =>
    invoke<CreatedVariant>("create_audio_variant", { projectId: input.projectId, sourceAudioId: input.sourceAudioId, label: input.label, speedRatio: input.speedRatio, preservePitch: input.preservePitch }),
  locateMediaTools: () => invoke<{ ffmpeg: { path: string; version: string | null } | null; ffprobe: string | null }>("locate_media_tools"),
  listHooks: (projectId: string) => invoke<Hook[]>("list_hooks", { projectId }),
  addHook: (projectId: string, text: string) => invoke<Hook>("add_hook", { projectId, text }),
  updateHook: (id: string, text: string) => invoke<void>("update_hook", { id, text }),
  deleteHook: (id: string) => invoke<void>("delete_hook", { id }),
  getSettings: () => invoke<Record<string, unknown>>("get_settings_raw"),
  setSetting: (key: string, value: unknown) => invoke<void>("set_setting", { key, value: JSON.stringify(value) }),
  getAppInfo: () => invoke<AppInfo>("get_app_info"),
  getSystemStatus: () => invoke<SystemStatus>("get_system_status"),
  completeOnboarding: () => invoke<void>("complete_onboarding"),
  getLyrics: (projectId: string) => invoke<LyricsDoc | null>("get_lyrics", { projectId }),
  saveLyrics: (input: { projectId: string; audioSourceId?: string | null; source: string; rawText: string; lines: { text: string; start_ms: number | null; end_ms: number | null }[] }) =>
    invoke<LyricsDoc>("save_lyrics", { projectId: input.projectId, audioSourceId: input.audioSourceId ?? null, source: input.source, rawText: input.rawText, lines: input.lines }),
  importSrt: (projectId: string, srtContent: string) => invoke<LyricsDoc>("import_srt", { projectId, srtContent }),
  exportSrt: (projectId: string) => invoke<string>("export_srt", { projectId }),
  importSrtFile: (projectId: string, path: string) => invoke<LyricsDoc>("import_srt_file", { projectId, path }),
  exportSrtFile: (projectId: string, path: string) => invoke<{ path: string; bytes: number }>("export_srt_file", { projectId, path }),
  createRenderJob: (req: RenderRequest) => invoke<RenderJob>("create_render_job", { projectId: req.project_id, req }),
  listRenderJobs: (projectId: string) => invoke<RenderJob[]>("list_render_jobs", { projectId }),
  enqueueRenderBatch: (projectId: string, requests: RenderRequest[]) => invoke<RenderJob[]>("enqueue_render_batch", { projectId, requests }),
  cancelRenderJob: (id: string) => invoke<void>("cancel_render_job", { id }),
  retryRenderJob: (id: string) => invoke<RenderJob>("retry_render_job", { id }),
  pauseRenderQueue: () => invoke<void>("pause_render_queue"),
  resumeRenderQueue: () => invoke<void>("resume_render_queue"),
  getQueueStatus: () => invoke<QueueStatus>("get_queue_status"),
  listVideos: (projectId: string) => invoke<GeneratedVideo[]>("list_videos", { projectId }),
  importFootageFile: (input: { projectId: string; sourcePath: string; copyIntoProject: boolean }) => invoke<FootageItem>("import_footage_file", { projectId: input.projectId, sourcePath: input.sourcePath, copyIntoProject: input.copyIntoProject }),
  listFootage: (projectId: string) => invoke<FootageItem[]>("list_footage", { projectId }),
  listCalendarEntries: () => invoke<CalendarEntry[]>("list_calendar_entries"),
  upsertCalendarEntry: (input: { id?: string | null; projectId?: string | null; title: string; platform?: string | null; status: string; scheduledAt?: string | null; notes?: string | null }) =>
    invoke<CalendarEntry>("upsert_calendar_entry", { id: input.id ?? null, projectId: input.projectId ?? null, title: input.title, platform: input.platform ?? null, status: input.status, scheduledAt: input.scheduledAt ?? null, notes: input.notes ?? null }),
  deleteCalendarEntry: (id: string) => invoke<void>("delete_calendar_entry", { id }),
  listDueReminders: () => invoke<DueReminder[]>("list_due_reminders"),
  syncReminderNotifications: () => invoke<ScheduledNotification[]>("sync_reminder_notifications"),
  listScheduledNotifications: () => invoke<ScheduledNotification[]>("list_scheduled_notifications"),
  fireDueNotifications: () => invoke<string[]>("fire_due_notifications"),
  listTemplates: () => invoke<Template[]>("list_templates"),
  saveTemplate: (input: { name: string; kind: string; configJson: string }) => invoke<Template>("save_template", { name: input.name, kind: input.kind, configJson: input.configJson }),
  deleteTemplate: (id: string) => invoke<void>("delete_template", { id }),
  exportTemplateFile: (id: string, destPath: string) => invoke<string>("export_template_file", { id, destPath }),
  importTemplateFile: (path: string) => invoke<Template>("import_template_file", { path }),
  exportProjectPackage: (projectId: string, destPath: string) => invoke<{ path: string }>("export_project_package", { projectId, destPath }),
  importProjectPackage: (packagePath: string) => invoke<{ project_id: string; name: string }>("import_project_package", { packagePath }),
  exportDiagnostics: () => invoke<string>("export_diagnostics"),
  detectHwAccel: () => invoke<Record<string, unknown>>("detect_hwaccel"),
  setPixabayApiKey: (key: string) => invoke<void>("set_setting", { key: "pixabay_api_key", value: JSON.stringify(key) }),
  getFfmpegManagerStatus: () => invoke<FfmpegManagerStatus>("get_ffmpeg_manager_status"),
  downloadManagedFfmpeg: () => invoke<FfmpegManagerStatus>("download_managed_ffmpeg"),
  setFfmpegSource: (mode: string) => invoke<FfmpegManagerStatus>("set_ffmpeg_source", { mode }),
  listWhisperModels: () => invoke<WhisperModelInfo[]>("list_whisper_models"),
  downloadWhisperModel: (id: string) => invoke<WhisperModelInfo>("download_whisper_model", { id }),
  deleteWhisperModel: (id: string) => invoke<void>("delete_whisper_model", { id }),
  getWhisperRuntimeStatus: () => invoke<WhisperRuntimeStatus>("get_whisper_runtime_status"),
  downloadWhisperRuntime: () => invoke<WhisperRuntimeStatus>("download_whisper_runtime"),
  transcribeAudio: (input: { projectId: string; audioSourceId: string; modelId: string; language?: string | null }) =>
    invoke<LyricsDoc>("transcribe_audio", input),
  pixabaySearch: (query: string, mediaType: "videos" | "images", perPage?: number) =>
    invoke<PixabaySearchResult>("pixabay_search", { query, mediaType, perPage: perPage ?? 20 }),
  pixabayDownload: (projectId: string, hit: PixabayHit) => invoke<FootageItem>("pixabay_download", { projectId, hit }),
  listSubtitleStyles: () => invoke<SubtitleStyleRecord[]>("list_subtitle_styles"),
  saveSubtitleStyle: (input: { name: string; config: SubtitleStyle }) => invoke<SubtitleStyleRecord>("save_subtitle_style", input),
  deleteSubtitleStyle: (id: string) => invoke<void>("delete_subtitle_style", { id }),
  getActiveSubtitleStyle: () => invoke<SubtitleStyle>("get_active_subtitle_style"),
  setActiveSubtitleStyle: (config: SubtitleStyle) => invoke<SubtitleStyle>("set_active_subtitle_style", { config }),
  listSystemFonts: () => invoke<string[]>("list_system_fonts"),
  renderSubtitlePreview: (input: { config: SubtitleStyle; sampleText: string; width?: number; height?: number }) =>
    invoke<string>("render_subtitle_preview", input),
  getTimeline: (projectId: string) => invoke<TimelineDoc>("get_timeline", { projectId }),
  saveTimeline: (projectId: string, segments: TimelineSegment[]) => invoke<TimelineDoc>("save_timeline", { projectId, segments }),
  validateTimeline: (segments: TimelineSegment[]) => invoke<number>("validate_timeline", { segments }),
  checkForUpdates: () => invoke<UpdateInfo>("check_for_updates"),
  dismissUpdate: (tag: string) => invoke<void>("dismiss_update", { tag }),
  downloadUpdate: (asset: UpdateAsset) => invoke<string>("download_update", { asset }),
  openInstaller: (path: string) => invoke<void>("open_installer", { path }),
  saveAutosave: (projectId: string, key: string, value: string) => invoke<void>("save_autosave", { projectId, key, value }),
  getAutosave: (projectId: string, key: string) => invoke<AutosaveState | null>("get_autosave", { projectId, key }),
  clearAutosave: (projectId: string, key: string) => invoke<void>("clear_autosave", { projectId, key }),
  findMissingMedia: (projectId: string) => invoke<MissingMediaReport>("find_missing_media", { projectId }),
  relinkMedia: (input: { projectId: string; kind: "audio" | "footage" | "video"; id: string; newPath: string }) =>
    invoke<void>("relink_media", input),
};

export type AppInfo = {
  version: string;
  data_dir: string;
  os: string;
  arch: string;
};

export type SystemStatus = {
  ffmpeg_found: boolean;
  ffmpeg_version: string | null;
  ffprobe_found: boolean;
  data_dir: string;
  onboarding_complete: boolean;
};

export type ProjectDetail = {
  id: string;
  name: string;
  artist_name: string | null;
  description: string | null;
  created_at: string;
  updated_at: string;
  audio_sources: AudioSource[];
  hooks: Hook[];
};

export type AudioSource = {
  id: string;
  project_id: string;
  role: string;
  label: string;
  file_path: string;
  original_file_path?: string | null;
  is_copy: boolean;
  duration_ms: number | null;
  sample_rate: number | null;
  channels: number | null;
  speed_ratio?: number | null;
  pitch_preserved?: boolean | null;
  source_audio_id?: string | null;
  created_at: string;
};

export type Hook = {
  id: string;
  project_id: string;
  text: string;
  position: number;
  created_at: string;
};

export type CreatedVariant = {
  id: string;
  label: string;
  file_path: string;
  duration_ms: number | null;
  speed_ratio: number;
  pitch_preserved: boolean;
};

export type LyricLine = {
  id: string;
  lyrics_id: string;
  line_index: number;
  text: string;
  start_ms: number | null;
  end_ms: number | null;
};

export type LyricsDoc = {
  id: string;
  project_id: string;
  audio_source_id: string | null;
  source: string;
  raw_text: string;
  lines: LyricLine[];
};

export type TimedLyricLine = { text: string; start_ms: number; end_ms: number };

export type SubtitleStyle = {
  font_name: string;
  font_size: number;
  primary_color: string;
  outline_color: string;
  back_color: string;
  outline: number;
  shadow: number;
  alignment: number;
  margin_v: number;
  bold: boolean;
  italic: boolean;
  border_style: number;
  karaoke: boolean;
  karaoke_color: string;
};

export type SubtitleStyleRecord = {
  id: string;
  name: string;
  config: SubtitleStyle;
  is_default: boolean;
  created_at: string;
};

export type TimelineSegment = {
  id: string;
  kind: "footage" | "color";
  source_path?: string | null;
  color: string;
  duration_ms: number;
  start_ms: number;
  fade_in_ms: number;
  fade_out_ms: number;
  zoom: number;
  effect: string;
};

export type TimelineDoc = { project_id: string; segments: TimelineSegment[]; updated_at: string };

export type RenderRequest = {
  project_id: string;
  audio_path: string;
  footage_path?: string | null;
  srt_path?: string | null;
  output_name: string;
  start_ms: number;
  duration_ms: number;
  width: number;
  height: number;
  fps: number;
  with_subtitles: boolean;
  lyrics_text?: string | null;
  lyric_lines?: TimedLyricLine[] | null;
  subtitle_style_json?: string | null;
  timeline_segments?: TimelineSegment[] | null;
  encoder?: string | null;
  quality?: string | null;
};

export type RenderJob = {
  id: string;
  project_id: string;
  video_id: string | null;
  status: string;
  progress: number;
  phase: string | null;
  error_message: string | null;
  output_path: string | null;
  created_at: string;
  updated_at: string;
};

export type QueueStatus = {
  paused: boolean;
  running: number;
  queued: number;
  completed: number;
  failed: number;
  canceled: number;
  max_parallel_jobs: number;
  free_disk_bytes: number;
  ffmpeg: string | null;
};

export type GeneratedVideo = {
  id: string;
  project_id: string;
  name: string;
  status: string;
  output_path: string | null;
  duration_ms: number | null;
  width: number | null;
  height: number | null;
  fps: number | null;
  file_size_bytes: number | null;
  error_message: string | null;
  created_at: string;
};

export type FootageItem = {
  id: string;
  project_id: string | null;
  source: string;
  file_path: string;
  duration_ms: number | null;
  width: number | null;
  height: number | null;
  created_at: string;
};
export type CalendarEntry = {
  id: string;
  project_id: string | null;
  title: string;
  platform: string | null;
  status: string;
  scheduled_at: string | null;
  notes: string | null;
  created_at: string;
};

export type DueReminder = { id: string; title: string; scheduled_at: string; project_id: string | null };
export type ScheduledNotification = {
  id: string;
  calendar_entry_id: string | null;
  fire_at: string;
  fired_at: string | null;
  status: string;
  message: string;
};

export type Template = {
  id: string;
  name: string;
  kind: string;
  config_json: string;
  is_builtin: boolean;
  created_at: string;
};

export type FfmpegManagerStatus = {
  current_path: string | null;
  version: string | null;
  ffprobe_path: string | null;
  managed_version: string | null;
  source_mode: string;
  download_url: string;
  approx_download_bytes: number;
  free_disk_bytes: number;
};

export type WhisperModelInfo = {
  id: string;
  display_name: string;
  size_bytes: number;
  downloaded_bytes: number;
  status: string;
  file_path: string | null;
  language: string;
  download_url: string;
};

export type WhisperRuntimeStatus = {
  installed: boolean;
  cli_path: string | null;
  version: string;
  platform: string;
  download_url: string | null;
  supports_auto_install: boolean;
  free_disk_bytes: number;
};

export type PixabayHit = {
  id: number;
  title: string;
  author: string;
  page_url: string;
  preview_url: string;
  download_url: string;
  tags: string;
  width: number | null;
  height: number | null;
  duration_ms: number | null;
  media_type: string;
  attribution: string;
};

export type PixabaySearchResult = { total: number; hits: PixabayHit[] };

export type UpdateAsset = { name: string; url: string; size_bytes: number };
export type UpdateInfo = {
  available: boolean;
  current_version: string;
  latest_version: string;
  release_name: string;
  release_notes: string;
  published_at: string;
  page_url: string;
  installer: UpdateAsset | null;
  repo: string;
  dismissed: boolean;
};

export type AutosaveState = { project_id: string; key: string; value: string; updated_at: string };
export type MissingMediaReport = { audio_sources: string[]; footage: string[]; generated_videos: string[] };
