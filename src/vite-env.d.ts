/*
 * Copyright (C) 2026 
 *
 * This program is free software: you can redistribute it and/or modify
 * it under the terms of the GNU Affero General Public License as
 * published by the Free Software Foundation, either version 3 of the
 * License, or (at your option) any later version.
 *
 * This program is distributed in the hope that it will be useful,
 * but WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the
 * GNU Affero General Public License for more details.
 *
 * You should have received a copy of the GNU Affero General Public License
 * along with this program. If not, see <http://www.gnu.org/licenses/>.
 */

/// <reference types="vite/client" />

type FileCategory = 'video' | 'audio' | 'image'

type ReportSummary = {
  total_videos: number
  duplicate_pairs: number
  high_confidence: number
  medium_confidence: number
  processing_time_seconds: number
  category_counts?: Record<FileCategory, number>
}

type ReportMeta = {
  scan_dir?: string
  scan_time?: string
}

type DuplicateGroup = {
  group_id: number
  confidence: 'high' | 'medium' | 'low'
  clip_similarity: number
  orb_match_rate: number
  videos: string[]
  category?: FileCategory
}

type ReportData = {
  meta?: ReportMeta
  summary: ReportSummary
  duplicate_groups: DuplicateGroup[]
  video_stats?: Record<string, { size_bytes: number; mtime: number }>
}

type RuntimeSettings = {
  pythonPath: string
  ffmpegPath: string
  ffprobePath: string
  hfToken: string
  modelDir: string
  cacheDir: string
  outputDir: string
  deleteMode: 'trash' | 'permanent'
  allowDeleteFallback: boolean
  defaults: {
    device: 'cuda' | 'cpu'
    interval: number
    clipThreshold: number
    orbThreshold: number
    topK: number
    batchSize: number
    workers: number
    resume: boolean
    minDuration: number
    orbFrames: number
  }
  detected: {
    pythonPath: string
    ffmpegPath: string
    ffprobePath: string
  }
}

type ListedVideo = {
  path: string
  name: string
  sizeBytes: number
  category: FileCategory
}

type WorkerProgress = {
  file: string
  frame_current: number
  frame_total: number
}

type AnalysisProgressEvent = {
  event: string
  phase?: string
  task?: string
  current_file?: string
  task_processed?: number
  task_total?: number
  overall_processed?: number
  overall_total?: number
  workers?: WorkerProgress[]
  duplicate_pairs?: number
  report_path?: string
  processed_videos?: number
  elapsed_seconds?: number
  message?: string
  code?: string
}

type LogSource = 'stdout' | 'stderr' | 'info'

type LogEntry = {
  source: LogSource
  message: string
}

type DuplicateProcessResult = {
  keepPaths: string[]
  results: Array<{
    path: string
    ok: boolean
    message?: string
  }>
}

interface ElectronApi {
  platform: string
  versions: {
    chrome: string
    electron: string
    node: string
  }
  getFilePath: (file: File) => string
  loadSettings: () => Promise<RuntimeSettings>
  saveSettings: (settings: Partial<RuntimeSettings>) => Promise<RuntimeSettings>
  getDefaultSettings: () => Promise<RuntimeSettings>
  pickFolder: () => Promise<string | null>
  pickFiles: () => Promise<string[] | null>
  listMedia: (rootDir: string) => Promise<ListedVideo[]>
  listMediaByPaths: (filePaths: string[]) => Promise<ListedVideo[]>
  onListMediaProgress: (listener: (payload: { found: number }) => void) => () => void
  startAnalysis: (payload: { inputDir: string; overrides: RuntimeSettings['defaults'] }) => Promise<{ ok: true }>
  cancelAnalysis: () => Promise<{ ok: true }>
  loadReport: (reportPath: string) => Promise<ReportData>
  processDuplicateGroup: (payload: {
    keepPaths: string[]
    deletePaths: string[]
    deleteMode: 'trash' | 'permanent'
    allowDeleteFallback: boolean
  }) => Promise<DuplicateProcessResult>
  openPath: (path: string) => Promise<string>
  minimizeWindow: () => Promise<void>
  maximizeWindow: () => Promise<void>
  closeWindow: () => Promise<void>
  isMaximized: () => Promise<boolean>
  onMaximizedChanged: (listener: (maximized: boolean) => void) => () => void
  onAnalysisStarted: (listener: (payload: { pythonCommand: string; inputDir: string }) => void) => () => void
  onAnalysisProgress: (listener: (payload: AnalysisProgressEvent) => void) => () => void
  onAnalysisLog: (listener: (payload: LogEntry) => void) => () => void
  onAnalysisError: (listener: (payload: { message: string }) => void) => () => void
  onAnalysisExit: (listener: (payload: { code: number }) => void) => () => void
}

interface Window {
  electronAPI: ElectronApi
}
