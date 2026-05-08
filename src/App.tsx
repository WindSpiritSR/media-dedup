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

import {
  Alert,
  App as AntApp,
  Button,
  Card,
  Checkbox,
  Col,
  ConfigProvider,
  Descriptions,
  Empty,
  Form,
  Input,
  InputNumber,
  Progress,
  Radio,
  Row,
  Select,
  Space,
  Spin,
  Statistic,
  Steps,
  Switch,
  Table,
  Tag,
  Tooltip,
  Typography,
} from 'antd'
import { useVirtualizer } from '@tanstack/react-virtual'
import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import i18n from './i18n'
import type { FileCategory } from './constants'
import './App.css'

type Confidence = 'high' | 'medium' | 'low'
type DeleteMode = 'trash' | 'permanent'
type Screen = 'workflow' | 'settings'
type WorkflowStep = 0 | 1 | 2 | 3

const fallbackSettings: RuntimeSettings = {
  pythonPath: '',
  ffmpegPath: '',
  ffprobePath: '',
  hfToken: '',
  modelDir: 'models',
  cacheDir: 'cache',
  outputDir: 'results',
  deleteMode: 'trash',
  allowDeleteFallback: false,
  defaults: {
    device: 'cuda',
    interval: 2,
    clipThreshold: 0.85,
    orbThreshold: 0.2,
    topK: 20,
    batchSize: 32,
    workers: 4,
    resume: false,
    minDuration: 0.1,
    orbFrames: 5,
  },
  detected: {
    pythonPath: '',
    ffmpegPath: '',
    ffprobePath: '',
  },
}

const CATEGORY_COLOR: Record<FileCategory, string> = {
  video: 'blue',
  audio: 'purple',
  image: 'green',
}

function TipLabel({ label, tip }: { label: string; tip: string }) {
  return (
    <span className="inline-flex items-center gap-1">
      {label}
      <Tooltip title={tip}>
        <span className="i-lucide-info w-3.5 h-3.5 opacity-40 cursor-help" />
      </Tooltip>
    </span>
  )
}

function formatBytes(num: number): string {
  const units = ['B', 'KB', 'MB', 'GB', 'TB']
  let value = num
  let index = 0
  while (value >= 1024 && index < units.length - 1) {
    value /= 1024
    index += 1
  }
  return `${value.toFixed(index === 0 ? 0 : 1)} ${units[index]}`
}

function TitleBar() {
  const { t } = useTranslation()
  const [isMaximized, setIsMaximized] = useState(false)

  useEffect(() => {
    window.electronAPI.isMaximized().then(setIsMaximized)
    const unsub = window.electronAPI.onMaximizedChanged(setIsMaximized)
    return unsub
  }, [])

  return (
    <div
      className="h-36px flex items-center justify-between px-3 shrink-0"
      style={{ WebkitAppRegion: 'drag' } as React.CSSProperties}
    >
      <span className="text-sm font-medium opacity-70 select-none">{t('titleBar.appTitle')}</span>
      <div className="flex items-center" style={{ WebkitAppRegion: 'no-drag' } as React.CSSProperties}>
        <button className="titlebar-btn" onClick={() => window.electronAPI.minimizeWindow()}>
          <span className="i-lucide-minus w-4 h-4" />
        </button>
        <button className="titlebar-btn" onClick={() => window.electronAPI.maximizeWindow()}>
          <span className={isMaximized ? 'i-lucide-copy w-4 h-4' : 'i-lucide-square w-4 h-4'} />
        </button>
        <button className="titlebar-btn close" onClick={() => window.electronAPI.closeWindow()}>
          <span className="i-lucide-x w-4 h-4" />
        </button>
      </div>
    </div>
  )
}

function formatFileSize(bytes: number): string {
  if (bytes <= 0) return '0 B'
  const units = ['B', 'KB', 'MB', 'GB', 'TB']
  const i = Math.min(Math.floor(Math.log(bytes) / Math.log(1024)), units.length - 1)
  return `${(bytes / 1024 ** i).toFixed(i === 0 ? 0 : 1)} ${units[i]}`
}

function ReportBoard({
  report,
  keepByGroup,
  onChooseKeep,
  onQuickSelect,
  onProcessGroup,
  onProcessAll,
}: {
  report: ReportData
  keepByGroup: Record<number, string[]>
  onChooseKeep: (groupId: number, filePath: string, checked: boolean) => void
  onQuickSelect: () => void
  onProcessGroup: (groupId: number) => void
  onProcessAll: () => void
}) {
  const { t } = useTranslation()
  const [activeGroupId, setActiveGroupId] = useState<number | null>(
    report.duplicate_groups.length > 0 ? report.duplicate_groups[0].group_id : null,
  )
  const scrollRef = useRef<HTMLDivElement>(null)

  const groupIndexMap = useMemo(() => {
    const map = new Map<number, number>()
    report.duplicate_groups.forEach((g, i) => map.set(g.group_id, i))
    return map
  }, [report.duplicate_groups])

  const groupsWithSelection = useMemo(() =>
    report.duplicate_groups.filter(
      (group) => (keepByGroup[group.group_id] ?? []).length > 0,
    ).length,
    [report.duplicate_groups, keepByGroup],
  )
  const allGroupsSelected = useMemo(() =>
    report.duplicate_groups.every(
      (group) => (keepByGroup[group.group_id] ?? []).length > 0,
    ),
    [report.duplicate_groups, keepByGroup],
  )

  const activeGroupIndex = useMemo(() =>
    activeGroupId != null ? (groupIndexMap.get(activeGroupId) ?? -1) : -1,
    [activeGroupId, groupIndexMap],
  )
  const activeGroup = useMemo(() =>
    activeGroupIndex >= 0 ? report.duplicate_groups[activeGroupIndex] : null,
    [activeGroupIndex, report.duplicate_groups],
  )

  const tableDataSource = useMemo(() =>
    activeGroup ? activeGroup.videos.map((videoPath) => ({ path: videoPath })) : [],
    [activeGroup],
  )
  const activeKeepSet = useMemo(() =>
    activeGroup ? new Set(keepByGroup[activeGroup.group_id] ?? []) : new Set<string>(),
    [activeGroup, keepByGroup],
  )

  const rightPanelRef = useRef<HTMLDivElement>(null)
  const [tableHeight, setTableHeight] = useState(400)

  useEffect(() => {
    const el = rightPanelRef.current
    if (!el) return
    const observer = new ResizeObserver((entries) => {
      const available = entries[0].contentRect.height - 120
      setTableHeight(Math.max(200, available))
    })
    observer.observe(el)
    return () => observer.disconnect()
  }, [])

  const confidenceTag = (confidence: Confidence) => {
    if (confidence === 'high') return <Tag color="red">{t('confidence.high')}</Tag>
    if (confidence === 'medium') return <Tag color="gold">{t('confidence.medium')}</Tag>
    return <Tag>{t('confidence.low')}</Tag>
  }

  const virtualizer = useVirtualizer({
    count: report.duplicate_groups.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => 44,
    overscan: 10,
  })

  const goToPrevGroup = useCallback(() => {
    if (activeGroupIndex > 0) {
      const prev = report.duplicate_groups[activeGroupIndex - 1]
      setActiveGroupId(prev.group_id)
      virtualizer.scrollToIndex(activeGroupIndex - 1, { align: 'auto' })
    }
  }, [activeGroupIndex, report.duplicate_groups, virtualizer])

  const goToNextGroup = useCallback(() => {
    if (activeGroupIndex < report.duplicate_groups.length - 1) {
      const next = report.duplicate_groups[activeGroupIndex + 1]
      setActiveGroupId(next.group_id)
      virtualizer.scrollToIndex(activeGroupIndex + 1, { align: 'auto' })
    }
  }, [activeGroupIndex, report.duplicate_groups, virtualizer])

  const locateActiveGroup = useCallback(() => {
    if (activeGroupIndex >= 0) {
      virtualizer.scrollToIndex(activeGroupIndex, { align: 'center' })
    }
  }, [activeGroupIndex, virtualizer])

  if (report.duplicate_groups.length === 0) {
    return (
      <Space direction="vertical" size={16} className="w-full">
        <Card>
          <Space direction="vertical" size={12} className="w-full">
            <Row gutter={[16, 16]}>
              <Col xs={24} md={6}><Statistic title={t('report.totalVideos')} value={report.summary.total_videos} /></Col>
              <Col xs={24} md={6}><Statistic title={t('report.duplicatePairs')} value={report.summary.duplicate_pairs} /></Col>
              <Col xs={24} md={6}><Statistic title={t('report.highConfidence')} value={report.summary.high_confidence} /></Col>
              <Col xs={24} md={6}>
                <div className="text-sm opacity-60 mb-1">{t('file.category')}</div>
                <Space size={4} wrap>
                  {report.summary.category_counts
                    ? Object.entries(report.summary.category_counts).map(([cat, count]) => (
                      <Tag key={cat} color={CATEGORY_COLOR[cat as FileCategory]}>{t(`category.${cat}`)}: {count}</Tag>
                    ))
                    : <Tag>{t('report.unknown')}</Tag>}
                </Space>
              </Col>
            </Row>
            <Descriptions bordered size="small" column={{ xs: 1, md: 2 }}>
              <Descriptions.Item label={t('report.scanDir')}>{report.meta?.scan_dir ?? t('report.unknown')}</Descriptions.Item>
              <Descriptions.Item label={t('report.scanTime')}>{report.meta?.scan_time ?? t('report.unknown')}</Descriptions.Item>
            </Descriptions>
          </Space>
        </Card>
        <Card><Empty description={t('report.noGroups')} /></Card>
      </Space>
    )
  }

  return (
    <div className="flex flex-col gap-4 h-full min-h-0">
      <Card>
        <Space direction="vertical" size={12} className="w-full">
          <Row gutter={[16, 16]}>
            <Col xs={24} md={6}><Statistic title={t('report.totalVideos')} value={report.summary.total_videos} /></Col>
            <Col xs={24} md={6}><Statistic title={t('report.duplicatePairs')} value={report.summary.duplicate_pairs} /></Col>
            <Col xs={24} md={6}><Statistic title={t('report.highConfidence')} value={report.summary.high_confidence} /></Col>
            <Col xs={24} md={6}>
              <div className="text-sm opacity-60 mb-1">{t('file.category')}</div>
              <Space size={4} wrap>
                {report.summary.category_counts
                  ? Object.entries(report.summary.category_counts).map(([cat, count]) => (
                    <Tag key={cat} color={CATEGORY_COLOR[cat as FileCategory]}>{t(`category.${cat}`)}: {count}</Tag>
                  ))
                  : <Tag>{t('report.unknown')}</Tag>}
              </Space>
            </Col>
          </Row>
          <Descriptions bordered size="small" column={{ xs: 1, md: 2 }}>
            <Descriptions.Item label={t('report.scanDir')}>{report.meta?.scan_dir ?? t('report.unknown')}</Descriptions.Item>
            <Descriptions.Item label={t('report.scanTime')}>{report.meta?.scan_time ?? t('report.unknown')}</Descriptions.Item>
          </Descriptions>
        </Space>
      </Card>

      <div className="flex gap-4 flex-1 min-h-0">
        {/* Left panel: virtual list */}
        <div className="w-340px shrink-0 flex flex-col min-h-0 rounded-lg bg-white/60 border border-[rgba(52,36,22,0.08)] overflow-hidden">
          <div className="flex items-center gap-1.5 px-2 py-1.5 border-b border-[rgba(52,36,22,0.08)]">
            <Button size="small" onClick={onQuickSelect}>{t('btn.quickSelect')}</Button>
            <Button size="small" type="primary" onClick={onProcessAll} disabled={!allGroupsSelected}>{t('btn.processAll')}</Button>
            <Tag className="m-0" color={allGroupsSelected ? 'green' : 'gold'}>
              {groupsWithSelection}/{report.duplicate_groups.length}
            </Tag>
            <span className="flex-1" />
            <Tooltip title={t('report.locateGroup')}>
              <span
                className="i-lucide-crosshair w-4 h-4 opacity-40 hover:opacity-100 cursor-pointer transition-opacity"
                onClick={locateActiveGroup}
              />
            </Tooltip>
          </div>
          <div ref={scrollRef} className="flex-1 overflow-auto py-1 min-h-0">
            <div style={{ height: virtualizer.getTotalSize(), position: 'relative' }}>
              {virtualizer.getVirtualItems().map((virtualRow) => {
                const group = report.duplicate_groups[virtualRow.index]
                const selected = keepByGroup[group.group_id] ?? []
                const isActive = activeGroupId === group.group_id
                const hasSelection = selected.length > 0
                const categoryLetter = group.category
                  ? group.category === 'video' ? 'V' : group.category === 'audio' ? 'A' : 'P'
                  : null
                const categoryColor = group.category
                  ? CATEGORY_COLOR[group.category]
                  : undefined

                return (
                  <div
                    key={group.group_id}
                    data-index={virtualRow.index}
                    ref={virtualizer.measureElement}
                    className="my-0.5"
                    style={{ position: 'absolute', top: 0, left: 0, width: '100%', transform: `translateY(${virtualRow.start}px)` }}
                  >
                    <div
                      className={`flex items-center gap-2 px-3 py-2 mx-1 my-0.5 rounded-md cursor-pointer transition-colors select-none ${
                        isActive
                          ? 'bg-[rgba(159,74,33,0.1)] border border-[rgba(159,74,33,0.3)]'
                          : 'border border-transparent hover:bg-white/80'
                      }`}
                      onClick={() => setActiveGroupId(group.group_id)}
                    >
                      {/* Status dot */}
                      <span className="relative flex shrink-0 w-4 h-4 items-center justify-center">
                        <span className={`w-2.5 h-2.5 rounded-full ${hasSelection ? 'bg-green-500' : 'bg-gray-300'}`} />
                        {selected.length > 1 && (
                          <span className="absolute -top-1.5 -right-2 min-w-14px h-14px flex items-center justify-center rounded-full bg-green-500 text-white text-9px leading-none px-0.5">
                            {selected.length}
                          </span>
                        )}
                      </span>

                      {/* Category */}
                      {categoryLetter && (
                        <Tag color={categoryColor} className="m-0">{categoryLetter}</Tag>
                      )}

                      {/* Title */}
                      <span className="flex-1 truncate text-sm">
                        {t('report.duplicateGroup')} {group.group_id}
                      </span>

                      {/* File count */}
                      <Tag className="m-0">{group.videos.length}</Tag>
                    </div>
                  </div>
                )
              })}
            </div>
          </div>
        </div>

        {/* Right panel: detail table */}
        <div ref={rightPanelRef} className="flex-1 min-w-0 flex flex-col min-h-0">
          {activeGroup ? (
            <>
              {/* Navigation bar */}
              <div className="flex items-center justify-between px-3 py-2 mb-3 rounded-lg bg-white/60 border border-[rgba(52,36,22,0.08)]">
                <Tooltip title={t('report.prevGroup')}>
                  <Button
                    type="text"
                    size="small"
                    disabled={activeGroupIndex <= 0}
                    onClick={goToPrevGroup}
                  >
                    <span className="i-lucide-chevron-left w-4 h-4" />
                  </Button>
                </Tooltip>

                <div className="flex items-center gap-2 flex-1 justify-center truncate">
                  <Typography.Text strong className="truncate">
                    {t('report.duplicateGroup')} {activeGroup.group_id}
                  </Typography.Text>
                  {confidenceTag(activeGroup.confidence)}
                </div>

                <Tooltip title={t('report.nextGroup')}>
                  <Button
                    type="text"
                    size="small"
                    disabled={activeGroupIndex >= report.duplicate_groups.length - 1}
                    onClick={goToNextGroup}
                  >
                    <span className="i-lucide-chevron-right w-4 h-4" />
                  </Button>
                </Tooltip>
              </div>

              {/* Process button */}
              <div className="mb-3 flex items-center justify-between">
                <Typography.Text type="secondary" className="text-xs">
                  {t('report.selectedCount', { count: (keepByGroup[activeGroup.group_id] ?? []).length })}
                  {' '}/ {activeGroup.videos.length} {t('report.files')}
                </Typography.Text>
                <Button
                  type="primary"
                  disabled={(keepByGroup[activeGroup.group_id] ?? []).length === 0}
                  onClick={() => onProcessGroup(activeGroup.group_id)}
                >
                  {t('btn.processGroup')}
                </Button>
              </div>

              {/* File table */}
              <div className="flex-1 min-h-0 overflow-hidden">
                <Table
                  virtual
                  rowKey="path"
                  size="small"
                  pagination={false}
                  sticky
                  dataSource={tableDataSource}
                  scroll={{ x: 'max-content', y: tableHeight }}
                  columns={[
                    {
                      title: t('file.selectToKeep'),
                      dataIndex: 'path',
                      width: 80,
                      align: 'center' as const,
                      render: (pathValue: string) => {
                        const checked = activeKeepSet.has(pathValue)
                        return (
                          <Checkbox
                            checked={checked}
                            onChange={(e) => onChooseKeep(activeGroup!.group_id, pathValue, e.target.checked)}
                          />
                        )
                      },
                    },
                    {
                      title: t('file.videoPath'),
                      dataIndex: 'path',
                      render: (pathValue: string) => (
                        <div className="flex flex-col gap-0.5">
                          <div className="flex items-center gap-1">
                            <Typography.Text className="break-all">{pathValue}</Typography.Text>
                            <Tooltip title={t('file.copyPath')}>
                              <span
                                className="i-lucide-copy text-xs opacity-50 hover:opacity-100 cursor-pointer transition-opacity"
                                onClick={() => navigator.clipboard.writeText(pathValue)}
                              />
                            </Tooltip>
                            <Tooltip title={t('file.openInExplorer')}>
                              <span
                                className="i-lucide-folder-open text-xs opacity-50 hover:opacity-100 cursor-pointer transition-opacity"
                                onClick={() => window.electronAPI.openPath(pathValue)}
                              />
                            </Tooltip>
                          </div>
                        </div>
                      ),
                    },
                    {
                      title: t('file.size'),
                      dataIndex: 'path',
                      width: 100,
                      render: (pathValue: string) => {
                        const stats = report.video_stats?.[pathValue]
                        return stats ? formatFileSize(stats.size_bytes) : '-'
                      },
                    },
                    {
                      title: t('file.modified'),
                      dataIndex: 'path',
                      width: 160,
                      render: (pathValue: string) => {
                        const stats = report.video_stats?.[pathValue]
                        return stats ? new Date(stats.mtime * 1000).toLocaleString() : '-'
                      },
                    },
                  ]}
                />
              </div>
            </>
          ) : (
            <div className="flex-1 grid place-items-center">
              <Empty description={t('report.noGroupSelected')} />
            </div>
          )}
        </div>
      </div>
    </div>
  )
}

function AppShell() {
  const { t } = useTranslation()
  const { message } = AntApp.useApp()
  const [screen, setScreen] = useState<Screen>('workflow')
  const [settings, setSettings] = useState<RuntimeSettings>(fallbackSettings)
  const [settingsDraft, setSettingsDraft] = useState<RuntimeSettings>(fallbackSettings)
  const [settingsLoading, setSettingsLoading] = useState(true)
  const [step, setStep] = useState<WorkflowStep>(0)
  const [folderPath, setFolderPath] = useState('')
  const [files, setFiles] = useState<ListedVideo[]>([])
  const [runOverrides, setRunOverrides] = useState<RuntimeSettings['defaults']>(fallbackSettings.defaults)
  const [report, setReport] = useState<ReportData | null>(null)
  const [reportError, setReportError] = useState<string | null>(null)
  const [reportLoading, setReportLoading] = useState(false)
  const [keepByGroup, setKeepByGroup] = useState<Record<number, string[]>>({})
  const [taskLabel, setTaskLabel] = useState('')
  const [taskPercent, setTaskPercent] = useState(0)
  const [overallPercent, setOverallPercent] = useState(0)
  const [isRunning, setIsRunning] = useState(false)
  const [logLines, setLogLines] = useState<LogEntry[]>([])
  const logRef = useRef<HTMLDivElement>(null)

  useEffect(() => {
    if (logRef.current) {
      logRef.current.scrollTop = logRef.current.scrollHeight
    }
  }, [logLines])
  const [frameProgress, setFrameProgress] = useState<{ file: string; current: number; total: number } | null>(null)
  const [fileListing, setFileListing] = useState(false)
  const [scanProgress, setScanProgress] = useState(0)
  const [isDragging, setIsDragging] = useState(false)
  const dragCounter = useRef(0)
  const fileListRef = useRef<HTMLDivElement>(null)

  const fileVirtualizer = useVirtualizer({
    count: files.length,
    getScrollElement: () => fileListRef.current,
    estimateSize: () => 72,
    overscan: 5,
  })

  const stepItems = useMemo(() => [
    { title: t('step.select') },
    { title: t('step.config') },
    { title: t('step.detect') },
    { title: t('step.report') },
  ], [t])

  useEffect(() => {
    void (async () => {
      try {
        const loaded = await window.electronAPI.loadSettings()
        setSettings(loaded)
        setSettingsDraft(loaded)
        setRunOverrides(loaded.defaults)
      } catch (error) {
        void message.error(error instanceof Error ? error.message : String(error))
      } finally {
        setSettingsLoading(false)
      }
    })()
  }, [message])

  useEffect(() => {
    const unsub = window.electronAPI.onListMediaProgress((payload) => {
      setScanProgress(payload.found)
    })
    return unsub
  }, [])

  useEffect(() => {
    const unsubStarted = window.electronAPI.onAnalysisStarted(() => {
      setIsRunning(true)
    })

    const unsubProgress = window.electronAPI.onAnalysisProgress(async (payload: AnalysisProgressEvent) => {
      if (payload.event === 'progress') {
        if (payload.task) setTaskLabel(payload.task)
        if (payload.task_total) setTaskPercent(Math.round((payload.task_processed! / payload.task_total) * 100))
        if (payload.overall_total) setOverallPercent(Math.round((payload.overall_processed! / payload.overall_total) * 100))
        if ((payload.phase === 'extract' || payload.phase === 'preload' || payload.phase === 'embed') && payload.workers && payload.workers.length > 0) {
          const w = payload.workers[0]
          setFrameProgress({ file: w.file, current: w.frame_current, total: w.frame_total })
        } else if (payload.phase && payload.phase !== 'extract' && payload.phase !== 'preload' && payload.phase !== 'embed') {
          setFrameProgress(null)
        }
      }
      if (payload.event === 'finished' && payload.report_path) {
        setOverallPercent(100)
        setTaskPercent(100)
        setFrameProgress(null)
        const loadedReport = await window.electronAPI.loadReport(payload.report_path)
        setReport(loadedReport)
        const initKeep: Record<number, string[]> = {}
        for (const g of loadedReport.duplicate_groups) {
          initKeep[g.group_id] = []
        }
        setKeepByGroup(initKeep)
        setStep(3)
        setReportLoading(false)
        setIsRunning(false)
      }
      if (payload.event === 'error') {
        setReportError(payload.message ?? null)
      }
      if (payload.event === 'log' && payload.message) {
        setLogLines((prev) => [...prev, { source: 'info', message: payload.message! }])
      }
    })

    const unsubLog = window.electronAPI.onAnalysisLog((entry) => {
      setLogLines((prev) => [...prev, entry])
    })

    const unsubError = window.electronAPI.onAnalysisError((payload: { message: string }) => {
      setReportLoading(false)
      setIsRunning(false)
      setReportError(payload.message)
    })

    const unsubExit = window.electronAPI.onAnalysisExit((payload: { code: number }) => {
      setIsRunning(false)
      if (payload.code !== 0 && payload.code !== 130) {
        setReportLoading(false)
        setReportError(`${t('msg.pythonExitCode')}: ${payload.code}`)
      }
    })

    return () => {
      unsubStarted()
      unsubProgress()
      unsubLog()
      unsubError()
      unsubExit()
    }
  }, [t])

  function startScanTracking() {
    setFileListing(true)
    setScanProgress(0)
  }

  function stopScanTracking() {
    setFileListing(false)
    setScanProgress(0)
  }

  async function handleOpenFolder() {
    const picked = await window.electronAPI.pickFolder()
    if (!picked) return
    startScanTracking()
    try {
      const listed = await window.electronAPI.listMedia(picked)
      setFolderPath(picked)
      setFiles(listed)
    } finally {
      stopScanTracking()
    }
  }

  async function handleOpenFiles() {
    const picked = await window.electronAPI.pickFiles()
    if (!picked || picked.length === 0) return
    startScanTracking()
    try {
      const listed = await window.electronAPI.listMediaByPaths(picked)
      setFolderPath(listed.map((f) => f.path).join('; '))
      setFiles(listed)
    } finally {
      stopScanTracking()
    }
  }

  async function handleDrop(event: React.DragEvent<HTMLDivElement>) {
    event.preventDefault()
    setIsDragging(false)
    const droppedFiles = Array.from(event.dataTransfer.files)
    if (droppedFiles.length === 0) return

    const getFilePath = window.electronAPI.getFilePath
    const firstPath = getFilePath(droppedFiles[0])
    if (!firstPath) return

    startScanTracking()
    try {
      // Multiple files dropped - treat as individual file selection
      if (droppedFiles.length > 1) {
        const paths = droppedFiles.map((f) => getFilePath(f))
        const listed = await window.electronAPI.listMediaByPaths(paths)
        setFolderPath(t('msg.dropDir'))
        setFiles(listed)
        return
      }

      // Single item dropped - try as directory first, then as file
      try {
        const listed = await window.electronAPI.listMedia(firstPath)
        if (listed.length > 0) {
          setFolderPath(firstPath)
          setFiles(listed)
          return
        }
      } catch {
        // not a directory, fall through
      }

      // Single file
      const listed = await window.electronAPI.listMediaByPaths([firstPath])
      if (listed.length > 0) {
        setFolderPath(t('msg.dropDir'))
        setFiles(listed)
      }
    } finally {
      stopScanTracking()
    }
  }

  function handleRemoveFile(filePath: string) {
    setFiles((prev) => prev.filter((f) => f.path !== filePath))
  }

  function handleClearFiles() {
    setFiles([])
    setFolderPath('')
  }

  async function handleSaveSettings() {
    const next = await window.electronAPI.saveSettings(settingsDraft)
    setSettings(next)
    setSettingsDraft(next)
    setRunOverrides(next.defaults)
    void message.success(t('msg.settingsSaved'))
    setScreen('workflow')
  }

  async function handleStartDetection() {
    setStep(2)
    setTaskLabel('')
    setTaskPercent(0)
    setOverallPercent(0)
    setLogLines([])
    setFrameProgress(null)
    setReportLoading(true)
    setReportError(null)

    try {
      await window.electronAPI.startAnalysis({ inputDir: folderPath, overrides: runOverrides })
    } catch (error) {
      setReportLoading(false)
      setReportError(error instanceof Error ? error.message : String(error))
    }
  }

  function handleChooseKeep(groupId: number, filePath: string, checked: boolean) {
    setKeepByGroup((prev): Record<number, string[]> => {
      const current = prev[groupId] ?? []
      if (checked) {
        if (current.includes(filePath)) return prev
        return { ...prev, [groupId]: [...current, filePath] }
      }
      return { ...prev, [groupId]: current.filter((p) => p !== filePath) }
    })
  }

  function handleQuickSelect() {
    if (!report) return
    const next: Record<number, string[]> = {}
    for (const group of report.duplicate_groups) {
      next[group.group_id] = group.videos[0] ? [group.videos[0]] : []
    }
    setKeepByGroup(next)
  }

  async function processGroup(groupId: number) {
    const currentReport = report
    if (!currentReport) return
    const group = currentReport.duplicate_groups.find((item) => item.group_id === groupId)
    if (!group) return
    const keepPaths = keepByGroup[groupId] ?? []
    if (keepPaths.length === 0) return
    const deletePaths = group.videos.filter((videoPath) => !keepPaths.includes(videoPath))
    let deletedPaths = deletePaths
    const result = await window.electronAPI.processDuplicateGroup({
      keepPaths,
      deletePaths,
      deleteMode: settings.deleteMode,
      allowDeleteFallback: settings.allowDeleteFallback,
    })
    deletedPaths = result.results.filter((item) => item.ok).map((item) => item.path)
    const failed = result.results.filter((item) => !item.ok)
    if (failed.length > 0) {
      void message.error(t('msg.filesFailed', { count: failed.length }))
    } else {
      void message.success(t('msg.groupProcessed'))
    }
    setReport((current) => {
      if (!current) return current
      return {
        ...current,
        duplicate_groups: current.duplicate_groups.map((g) => {
          if (g.group_id !== groupId) return g
          return { ...g, videos: g.videos.filter((vp) => keepPaths.includes(vp) || !deletedPaths.includes(vp)) }
        }),
      }
    })
  }

  async function processAllGroups() {
    if (!report) return
    const allSelected = report.duplicate_groups.every((group) => (keepByGroup[group.group_id] ?? []).length > 0)
    if (!allSelected) {
      void message.warning(t('msg.selectKeepFirst'))
      return
    }
    for (const group of report.duplicate_groups) {
      await processGroup(group.group_id)
    }
    void message.success(t('msg.allProcessed'))
  }

  if (settingsLoading) {
    return <div className="h-screen grid place-items-center bg-[#f4efe7]"><Spin size="large" /></div>
  }

  return (
    <div className="h-screen flex flex-col bg-[#f4efe7] overflow-hidden">
      <TitleBar />

      {screen === 'settings' ? (
        <div className="flex-1 overflow-auto p-4">
          <Space direction="vertical" size={16} className="w-full">
            <Form layout="vertical">
              <Card title={t('settings.sectionApp')}>
                <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
                  <Form.Item label={t('settings.language')} className="md:col-span-2">
                    <Select
                      value={i18n.language}
                      onChange={(lng) => void i18n.changeLanguage(lng)}
                      options={[
                        { value: 'zh', label: '中文' },
                        { value: 'en', label: 'English' },
                      ]}
                    />
                  </Form.Item>
                </div>
              </Card>

              <Card title={t('settings.sectionRuntime')} className="mt-4">
                <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
                  <Form.Item label={t('settings.pythonPath')} className="md:col-span-2">
                    <Input value={settingsDraft.pythonPath} onChange={(e) => setSettingsDraft((p) => ({ ...p, pythonPath: e.target.value }))} placeholder={settingsDraft.detected.pythonPath || t('settings.autoDetectPlaceholder')} />
                  </Form.Item>
                  <Form.Item label={t('settings.ffmpegPath')} className="md:col-span-2">
                    <Input value={settingsDraft.ffmpegPath} onChange={(e) => setSettingsDraft((p) => ({ ...p, ffmpegPath: e.target.value }))} placeholder={settingsDraft.detected.ffmpegPath || t('settings.autoDetectPlaceholder')} />
                  </Form.Item>
                  <Form.Item label={t('settings.ffprobePath')} className="md:col-span-2">
                    <Input value={settingsDraft.ffprobePath} onChange={(e) => setSettingsDraft((p) => ({ ...p, ffprobePath: e.target.value }))} placeholder={settingsDraft.detected.ffprobePath || t('settings.autoDetectPlaceholder')} />
                  </Form.Item>
                  <Form.Item label={<TipLabel label={t('settings.hfToken')} tip={t('settings.tip.hfToken')} />} className="md:col-span-2">
                    <Input.Password value={settingsDraft.hfToken} onChange={(e) => setSettingsDraft((p) => ({ ...p, hfToken: e.target.value }))} placeholder="hf_xxxxxxxxxxxx" />
                  </Form.Item>
                </div>
              </Card>

              <Card title={t('settings.sectionDirectories')} className="mt-4">
                <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
                  <Form.Item label={t('settings.modelDir')}>
                    <Input value={settingsDraft.modelDir} onChange={(e) => setSettingsDraft((p) => ({ ...p, modelDir: e.target.value }))} />
                  </Form.Item>
                  <Form.Item label={t('settings.cacheDir')}>
                    <Input value={settingsDraft.cacheDir} onChange={(e) => setSettingsDraft((p) => ({ ...p, cacheDir: e.target.value }))} />
                  </Form.Item>
                  <Form.Item label={t('settings.outputDir')}>
                    <Input value={settingsDraft.outputDir} onChange={(e) => setSettingsDraft((p) => ({ ...p, outputDir: e.target.value }))} />
                  </Form.Item>
                </div>
              </Card>

              <Card title={t('settings.sectionDelete')} className="mt-4">
                <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
                  <Form.Item label={<TipLabel label={t('settings.deleteMode')} tip={t('settings.tip.deleteMode')} />}>
                    <Radio.Group value={settingsDraft.deleteMode} onChange={(e) => setSettingsDraft((p) => ({ ...p, deleteMode: e.target.value as DeleteMode }))}>
                      <Radio.Button value="trash">{t('settings.trash')}</Radio.Button>
                      <Radio.Button value="permanent">{t('settings.permanent')}</Radio.Button>
                    </Radio.Group>
                  </Form.Item>
                  <Form.Item label={<TipLabel label={t('settings.deleteFallback')} tip={t('settings.tip.deleteFallback')} />}>
                    <Switch checked={settingsDraft.allowDeleteFallback} onChange={(c) => setSettingsDraft((p) => ({ ...p, allowDeleteFallback: c }))} />
                  </Form.Item>
                </div>
              </Card>

              <Card title={t('settings.sectionDetection')} className="mt-4">
                <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
                  <Form.Item label={<TipLabel label={t('settings.defaultInterval')} tip={t('settings.tip.interval')} />}>
                    <InputNumber className="w-full" min={0.1} step={0.1} value={settingsDraft.defaults.interval} onChange={(v) => setSettingsDraft((p) => ({ ...p, defaults: { ...p.defaults, interval: v ?? p.defaults.interval } }))} />
                  </Form.Item>
                  <Form.Item label={<TipLabel label={t('settings.defaultClipThreshold')} tip={t('settings.tip.clipThreshold')} />}>
                    <InputNumber className="w-full" min={0} max={1} step={0.01} value={settingsDraft.defaults.clipThreshold} onChange={(v) => setSettingsDraft((p) => ({ ...p, defaults: { ...p.defaults, clipThreshold: v ?? p.defaults.clipThreshold } }))} />
                  </Form.Item>
                  <Form.Item label={<TipLabel label={t('settings.defaultOrbThreshold')} tip={t('settings.tip.orbThreshold')} />}>
                    <InputNumber className="w-full" min={0} max={1} step={0.01} value={settingsDraft.defaults.orbThreshold} onChange={(v) => setSettingsDraft((p) => ({ ...p, defaults: { ...p.defaults, orbThreshold: v ?? p.defaults.orbThreshold } }))} />
                  </Form.Item>
                  <Form.Item label={<TipLabel label={t('settings.defaultBatchSize')} tip={t('settings.tip.batchSize')} />}>
                    <InputNumber className="w-full" min={1} step={1} value={settingsDraft.defaults.batchSize} onChange={(v) => setSettingsDraft((p) => ({ ...p, defaults: { ...p.defaults, batchSize: v ?? p.defaults.batchSize } }))} />
                  </Form.Item>
                  <Form.Item label={<TipLabel label={t('settings.defaultWorkers')} tip={t('settings.tip.workers')} />}>
                    <InputNumber className="w-full" min={1} step={1} value={settingsDraft.defaults.workers} onChange={(v) => setSettingsDraft((p) => ({ ...p, defaults: { ...p.defaults, workers: v ?? p.defaults.workers } }))} />
                  </Form.Item>
                  <Form.Item label={<TipLabel label={t('settings.defaultTopK')} tip={t('settings.tip.topK')} />}>
                    <InputNumber className="w-full" min={1} step={1} value={settingsDraft.defaults.topK} onChange={(v) => setSettingsDraft((p) => ({ ...p, defaults: { ...p.defaults, topK: v ?? p.defaults.topK } }))} />
                  </Form.Item>
                  <Form.Item label={<TipLabel label={t('settings.defaultMinDuration')} tip={t('settings.tip.minDuration')} />}>
                    <InputNumber className="w-full" min={0} step={0.1} value={settingsDraft.defaults.minDuration} onChange={(v) => setSettingsDraft((p) => ({ ...p, defaults: { ...p.defaults, minDuration: v ?? p.defaults.minDuration } }))} />
                  </Form.Item>
                  <Form.Item label={<TipLabel label={t('settings.defaultOrbFrames')} tip={t('settings.tip.orbFrames')} />}>
                    <InputNumber className="w-full" min={1} step={1} value={settingsDraft.defaults.orbFrames} onChange={(v) => setSettingsDraft((p) => ({ ...p, defaults: { ...p.defaults, orbFrames: v ?? p.defaults.orbFrames } }))} />
                  </Form.Item>
                  <Form.Item label={<TipLabel label={t('settings.resumeCache')} tip={t('settings.tip.resumeCache')} />} className="md:col-span-2">
                    <Switch checked={settingsDraft.defaults.resume} onChange={(c) => setSettingsDraft((p) => ({ ...p, defaults: { ...p.defaults, resume: c } }))} />
                  </Form.Item>
                </div>
              </Card>
            </Form>
            <Space>
              <Button type="primary" onClick={handleSaveSettings}>{t('btn.saveSettings')}</Button>
              <Button onClick={() => setScreen('workflow')}>{t('btn.backToHome')}</Button>
            </Space>
          </Space>
        </div>
      ) : (
        <div className="flex-1 flex flex-col min-h-0">
          <div className="flex items-center justify-between px-4 pt-3 pb-3 shrink-0">
            <div className="flex items-center gap-2 flex-1 mr-4">
              {step > 0 && (
                <Button
                  disabled={step === 2 && isRunning}
                  onClick={() => setStep((step - 1) as WorkflowStep)}
                >
                  <span className="i-lucide-arrow-left w-4 h-4" />
                </Button>
              )}
              <Steps current={step} items={stepItems} className="flex-1" />
            </div>
            <Button onClick={() => setScreen('settings')}>{t('btn.globalSettings')}</Button>
          </div>

          <div className="flex-1 overflow-auto px-4 py-3 pb-8 min-h-0">
          <div className="grid grid-cols-1 gap-4">
            {step === 0 && (
              <Card
                className={`relative grid place-items-center text-center min-h-280px p-6 transition-all ${
                  files.length === 0
                    ? 'border-2 border-dashed border-[rgba(196,126,58,0.42)]'
                    : ''
                } ${isDragging ? 'ring-2 ring-[rgba(123,68,16,0.8)] bg-[rgba(255,239,217,0.96)]' : ''}`}
                onDragEnter={(e) => { e.preventDefault(); dragCounter.current++; setIsDragging(true) }}
                onDragOver={(e) => { e.preventDefault() }}
                onDragLeave={(e) => { e.preventDefault(); dragCounter.current--; if (dragCounter.current <= 0) { dragCounter.current = 0; setIsDragging(false) } }}
                onDrop={(e) => { dragCounter.current = 0; handleDrop(e) }}
              >
                {isDragging && (
                  <div className="absolute inset-0 z-10 grid place-items-center bg-white/70 backdrop-blur-sm rounded-2xl pointer-events-none">
                    <Typography.Title level={3} className="opacity-80">{t('dropZone.hint')}</Typography.Title>
                  </div>
                )}

                {fileListing && (
                  <div className="mb-3 w-full max-w-sm">
                    <div className="text-sm opacity-60 mb-1">
                      {t('msg.scanning')}{scanProgress > 0 && ` — ${scanProgress} ${t('file.count')}`}
                    </div>
                    <Progress percent={99} status="active" showInfo={false} />
                  </div>
                )}
                {files.length === 0 ? (
                  <Space direction="vertical" size={12}>
                    <Typography.Title level={3}>{t('dropZone.hint')}</Typography.Title>
                    <Typography.Paragraph className="opacity-60">{t('dropZone.sub')}</Typography.Paragraph>
                    <Space wrap>
                      <Button onClick={handleOpenFolder}>{t('btn.selectFolder')}</Button>
                      <Button onClick={handleOpenFiles}>{t('btn.selectFiles')}</Button>
                    </Space>
                  </Space>
                ) : (
                  <div className="w-full text-left">
                    <div className="flex items-center justify-between mb-3">
                      <Space>
                        <Typography.Text strong>{t('file.selected')}:</Typography.Text>
                        <Typography.Text className="opacity-60" copyable>{folderPath}</Typography.Text>
                        <Tag>{files.length} {t('file.count')}</Tag>
                      </Space>
                      <Button size="small" danger onClick={handleClearFiles}>{t('btn.clear')}</Button>
                    </div>
                    <div ref={fileListRef} className="max-h-320px overflow-auto py-1 pr-1">
                      <div style={{ height: fileVirtualizer.getTotalSize(), position: 'relative' }}>
                        {fileVirtualizer.getVirtualItems().map((virtualRow) => {
                          const file = files[virtualRow.index]
                          return (
                            <div
                              key={file.path}
                              data-index={virtualRow.index}
                              ref={fileVirtualizer.measureElement}
                              style={{ position: 'absolute', top: 0, left: 0, width: '100%', transform: `translateY(${virtualRow.start}px)` }}
                            >
                              <div className="flex items-center justify-between gap-3 p-3 mb-2 rounded-xl bg-white/78 border border-[rgba(52,36,22,0.08)]">
                                <div className="flex-1 min-w-0">
                                  <div className="flex items-center gap-2">
                                    <Typography.Text strong className="truncate">{file.name}</Typography.Text>
                                    <Tag color={CATEGORY_COLOR[file.category]}>{t(`category.${file.category}`)}</Tag>
                                  </div>
                                  <div className="text-sm opacity-50 truncate">{file.path}</div>
                                </div>
                                <Space size={8}>
                                  <Tag>{formatBytes(file.sizeBytes)}</Tag>
                                  <Button type="text" size="small" danger onClick={() => handleRemoveFile(file.path)}>
                                    <span className="i-lucide-x w-4 h-4" />
                                  </Button>
                                </Space>
                              </div>
                            </div>
                          )
                        })}
                      </div>
                    </div>
                    <div className="mt-4 text-center">
                      <Space wrap>
                        <Button onClick={handleOpenFolder}>{t('btn.selectFolder')}</Button>
                        <Button onClick={handleOpenFiles}>{t('btn.selectFiles')}</Button>
                        <Button type="primary" onClick={() => setStep(1)}>{t('btn.continue')}</Button>
                      </Space>
                    </div>
                  </div>
                )}
              </Card>
            )}

            {step === 1 && (
              <Card title={t('detect.confirmTitle')}>
                <Space direction="vertical" size={16} className="w-full">
                  <Descriptions bordered size="small" column={{ xs: 1, md: 2 }}>
                    <Descriptions.Item label={t('detect.scanDir')}>{folderPath || '-'}</Descriptions.Item>
                    <Descriptions.Item label={t('file.count')}>{files.length}</Descriptions.Item>
                  </Descriptions>
                  <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
                    <Form.Item label={t('settings.device')}>
                      <Radio.Group value={runOverrides.device} onChange={(e) => setRunOverrides((p) => ({ ...p, device: e.target.value as 'cuda' | 'cpu' }))}>
                        <Radio.Button value="cuda">CUDA</Radio.Button>
                        <Radio.Button value="cpu">CPU</Radio.Button>
                      </Radio.Group>
                    </Form.Item>
                    <Form.Item label={<TipLabel label={t('settings.interval')} tip={t('settings.tip.interval')} />}>
                      <InputNumber className="w-full" min={0.1} step={0.1} value={runOverrides.interval} onChange={(v) => setRunOverrides((p) => ({ ...p, interval: v ?? p.interval }))} />
                    </Form.Item>
                    <Form.Item label={<TipLabel label={t('settings.clipThreshold')} tip={t('settings.tip.clipThreshold')} />}>
                      <InputNumber className="w-full" min={0} max={1} step={0.01} value={runOverrides.clipThreshold} onChange={(v) => setRunOverrides((p) => ({ ...p, clipThreshold: v ?? p.clipThreshold }))} />
                    </Form.Item>
                    <Form.Item label={<TipLabel label={t('settings.orbThreshold')} tip={t('settings.tip.orbThreshold')} />}>
                      <InputNumber className="w-full" min={0} max={1} step={0.01} value={runOverrides.orbThreshold} onChange={(v) => setRunOverrides((p) => ({ ...p, orbThreshold: v ?? p.orbThreshold }))} />
                    </Form.Item>
                    <Form.Item label={<TipLabel label={t('settings.topK')} tip={t('settings.tip.topK')} />}>
                      <InputNumber className="w-full" min={1} step={1} value={runOverrides.topK} onChange={(v) => setRunOverrides((p) => ({ ...p, topK: v ?? p.topK }))} />
                    </Form.Item>
                    <Form.Item label={<TipLabel label={t('settings.batchSize')} tip={t('settings.tip.batchSize')} />}>
                      <InputNumber className="w-full" min={1} step={1} value={runOverrides.batchSize} onChange={(v) => setRunOverrides((p) => ({ ...p, batchSize: v ?? p.batchSize }))} />
                    </Form.Item>
                    <Form.Item label={<TipLabel label={t('settings.workers')} tip={t('settings.tip.workers')} />}>
                      <InputNumber className="w-full" min={1} step={1} value={runOverrides.workers} onChange={(v) => setRunOverrides((p) => ({ ...p, workers: v ?? p.workers }))} />
                    </Form.Item>
                    <Form.Item label={<TipLabel label={t('settings.minDuration')} tip={t('settings.tip.minDuration')} />}>
                      <InputNumber className="w-full" min={0} step={0.1} value={runOverrides.minDuration} onChange={(v) => setRunOverrides((p) => ({ ...p, minDuration: v ?? p.minDuration }))} />
                    </Form.Item>
                    <Form.Item label={<TipLabel label={t('settings.orbFrames')} tip={t('settings.tip.orbFrames')} />}>
                      <InputNumber className="w-full" min={1} step={1} value={runOverrides.orbFrames} onChange={(v) => setRunOverrides((p) => ({ ...p, orbFrames: v ?? p.orbFrames }))} />
                    </Form.Item>
                    <Form.Item label={<TipLabel label={t('settings.resumeCache')} tip={t('settings.tip.resumeCache')} />}>
                      <Switch checked={runOverrides.resume} onChange={(c) => setRunOverrides((p) => ({ ...p, resume: c }))} />
                    </Form.Item>
                  </div>
                  <Button type="primary" disabled={files.length === 0 || isRunning} onClick={handleStartDetection}>{t('btn.startDetection')}</Button>
                </Space>
              </Card>
            )}

            {step === 2 && (
              <Card
                title={
                  <div className="flex items-center justify-between">
                    <span>{t('detect.title')}</span>
                    <Button danger size="small" disabled={!isRunning} onClick={() => void window.electronAPI.cancelAnalysis()}>
                      {t('btn.cancelDetection')}
                    </Button>
                  </div>
                }
              >
                <Space direction="vertical" size={16} className="w-full">
                  <div>
                    <div className="text-sm opacity-60 mb-1">{t('detect.overallProgress')}</div>
                    <Progress percent={overallPercent} status={reportLoading ? 'active' : reportError ? 'exception' : 'success'} />
                  </div>
                  <div>
                    <div className="text-sm opacity-60 mb-1">{taskLabel || t('detect.waiting')}</div>
                    <Progress percent={taskPercent} />
                  </div>
                  {frameProgress && (
                    <div>
                      <div className="text-xs opacity-50 truncate mb-0.5">{frameProgress.file}</div>
                      <Progress
                        percent={frameProgress.total > 0 ? Math.round((frameProgress.current / frameProgress.total) * 100) : 0}
                        format={() => `${frameProgress.current} / ${frameProgress.total}`}
                      />
                    </div>
                  )}
                  <Descriptions bordered size="small" column={1}>
                    <Descriptions.Item label={t('detect.currentDir')}>{folderPath || '-'}</Descriptions.Item>
                    <Descriptions.Item label={t('detect.totalFiles')}>{files.length}</Descriptions.Item>
                  </Descriptions>
                  <div ref={logRef} className="p-3 rounded-2xl bg-#201810 text-#fdf6ec font-mono text-xs h-300px overflow-auto whitespace-pre-wrap">
                    {logLines.length > 0 ? logLines.map((entry, i) => (
                      <div key={i}>
                        <span className={entry.source === 'stderr' ? 'text-red-400' : entry.source === 'info' ? 'text-blue-400' : 'text-green-400'}>
                          [{entry.source === 'stderr' ? 'ERR' : entry.source === 'info' ? 'INFO' : 'LOG'}]
                        </span>
                        {' '}{entry.message}
                      </div>
                    )) : <span className="opacity-40">...</span>}
                  </div>
                  {reportError && <Alert type="error" showIcon message={t('detect.reportLoadFailed')} description={reportError} />}
                </Space>
              </Card>
            )}

            {step === 3 && (
              report ? (
                <div className="flex-1 flex flex-col min-h-0">
                  <ReportBoard
                    report={report}
                    keepByGroup={keepByGroup}
                    onChooseKeep={handleChooseKeep}
                    onQuickSelect={handleQuickSelect}
                    onProcessGroup={(groupId) => void processGroup(groupId)}
                    onProcessAll={() => void processAllGroups()}
                  />
                </div>
              ) : (
                <Card><Empty description={t('detect.notLoaded')} /></Card>
              )
            )}
          </div>
          </div>
        </div>
      )}
    </div>
  )
}

function App() {
  return (
    <ConfigProvider
      theme={{
        token: {
          borderRadius: 16,
          colorPrimary: '#9f4a21',
          colorInfo: '#9f4a21',
          colorBgContainer: 'rgba(255, 251, 246, 0.84)',
          fontFamily: 'Segoe UI, PingFang SC, Microsoft YaHei, sans-serif',
        },
      }}
    >
      <AntApp>
        <AppShell />
      </AntApp>
    </ConfigProvider>
  )
}

export default App
