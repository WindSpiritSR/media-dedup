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

import { app, BrowserWindow, dialog, ipcMain, shell } from 'electron'
import fs from 'node:fs/promises'
import path from 'node:path'
import { loadReportFile, processDuplicateGroup } from './file-operations.js'
import { cancelAnalysis, startAnalysis } from './python-runner.js'
import { defaultRuntimeSettings, loadRuntimeSettings, saveRuntimeSettings } from './settings.js'

const isDev = !app.isPackaged

type FileCategory = 'video' | 'audio' | 'image'

const FILE_TYPE_MAP: Record<string, { label: string; extensions: string[] }> = {
  video: {
    label: 'Video',
    extensions: [
      '.mp4', '.mkv', '.avi', '.mov', '.flv', '.wmv', '.webm', '.ts', '.m4v',
      '.mpg', '.mpeg', '.3gp', '.vob', '.rm', '.rmvb', '.asf',
    ],
  },
  audio: {
    label: 'Audio',
    extensions: [
      '.mp3', '.wav', '.flac', '.aac', '.ogg', '.wma', '.m4a', '.opus', '.ape', '.alac',
    ],
  },
  image: {
    label: 'Image',
    extensions: [
      '.jpg', '.jpeg', '.png', '.gif', '.bmp', '.webp', '.tiff', '.svg', '.ico',
      '.heic', '.heif', '.avif',
    ],
  },
}

const ALL_EXTENSIONS = new Set(
  Object.values(FILE_TYPE_MAP).flatMap((cat) => cat.extensions),
)

type ListedFile = {
  path: string
  name: string
  sizeBytes: number
  category: FileCategory
}

function getCategoryByExtension(ext: string): FileCategory | null {
  const lower = ext.toLowerCase()
  for (const [category, info] of Object.entries(FILE_TYPE_MAP)) {
    if (info.extensions.includes(lower)) return category as FileCategory
  }
  return null
}

async function collectMediaFiles(rootDir: string, window: BrowserWindow | null = null): Promise<ListedFile[]> {
  const stat = await fs.stat(rootDir)
  if (!stat.isDirectory()) return []

  const results: ListedFile[] = []
  let lastEmit = 0

  async function walk(dir: string): Promise<void> {
    const entries = await fs.readdir(dir, { withFileTypes: true })
    for (const entry of entries) {
      const fullPath = path.join(dir, entry.name)
      if (entry.isDirectory()) {
        await walk(fullPath)
        continue
      }
      if (!entry.isFile()) continue
      const ext = path.extname(entry.name).toLowerCase()
      const category = getCategoryByExtension(ext)
      if (!category) continue
      const stat = await fs.stat(fullPath)
      results.push({ path: fullPath, name: entry.name, sizeBytes: stat.size, category })
      const now = Date.now()
      if (window && now - lastEmit > 100) {
        lastEmit = now
        window.webContents.send('fs:list-media-progress', { found: results.length })
      }
    }
  }

  await walk(rootDir)
  results.sort((left, right) => left.path.localeCompare(right.path, 'zh-CN'))
  return results
}

function getConfigDir(): string {
  if (isDev) {
    return app.getAppPath()
  }
  return path.dirname(process.execPath)
}

function registerIpcHandlers(window: BrowserWindow) {
  ipcMain.handle('settings:load', async () => loadRuntimeSettings(getConfigDir()))
  ipcMain.handle('settings:save', async (_event, payload) => saveRuntimeSettings(getConfigDir(), payload))
  ipcMain.handle('settings:defaults', async () => defaultRuntimeSettings())

  ipcMain.handle('dialog:pick-folder', async () => {
    const result = await dialog.showOpenDialog(window, {
      properties: ['openDirectory'],
      title: 'Select directory to scan',
    })
    if (result.canceled || result.filePaths.length === 0) return null
    return result.filePaths[0]
  })

  ipcMain.handle('dialog:pick-files', async () => {
    const extensions = [...ALL_EXTENSIONS].map((e) => e.slice(1))
    const result = await dialog.showOpenDialog(window, {
      properties: ['openFile', 'multiSelections'],
      title: 'Select media files',
      filters: [{ name: 'Media Files', extensions }],
    })
    if (result.canceled || result.filePaths.length === 0) return null
    return result.filePaths
  })

  ipcMain.handle('fs:list-media', async (_event, rootDir: string) => collectMediaFiles(rootDir, window))

  ipcMain.handle('fs:list-media-paths', async (_event, filePaths: string[]) => {
    const results: ListedFile[] = []
    for (const p of filePaths) {
      try {
        const ext = path.extname(p).toLowerCase()
        const category = getCategoryByExtension(ext)
        if (!category) continue
        const stat = await fs.stat(p)
        if (stat.isFile()) {
          results.push({ path: p, name: path.basename(p), sizeBytes: stat.size, category })
        }
      } catch {
        // skip inaccessible files
      }
    }
    return results
  })

  ipcMain.handle('analysis:start', async (event, payload) => {
    const rootDir = isDev ? app.getAppPath() : path.join(process.resourcesPath, 'engine')
    const engineDir = isDev ? path.join(rootDir, 'service') : rootDir
    const settings = await loadRuntimeSettings(getConfigDir())
    return startAnalysis({
      payload,
      settings,
      rootDir,
      engineDir,
      window: BrowserWindow.fromWebContents(event.sender),
    })
  })

  ipcMain.handle('analysis:cancel', async () => cancelAnalysis())
  ipcMain.handle('report:load', async (_event, reportPath: string) => loadReportFile(reportPath))
  ipcMain.handle('duplicates:process-group', async (_event, payload) => processDuplicateGroup(payload))
  ipcMain.handle('shell:open-path', async (_event, filePath: string) => shell.openPath(filePath))

  ipcMain.handle('window:minimize', () => window.minimize())
  ipcMain.handle('window:maximize', () => {
    if (window.isMaximized()) {
      window.unmaximize()
    } else {
      window.maximize()
    }
  })
  ipcMain.handle('window:close', () => window.close())
  ipcMain.handle('window:is-maximized', () => window.isMaximized())
}

async function createWindow() {
  const window = new BrowserWindow({
    width: 1360,
    height: 900,
    minWidth: 1120,
    minHeight: 760,
    frame: false,
    backgroundColor: '#f4efe7',
    autoHideMenuBar: true,
    webPreferences: {
      preload: path.join(__dirname, 'preload.js'),
      contextIsolation: true,
      nodeIntegration: false,
    },
  })

  window.on('maximize', () => window.webContents.send('window:maximized-changed', true))
  window.on('unmaximize', () => window.webContents.send('window:maximized-changed', false))

  registerIpcHandlers(window)

  if (isDev) {
    await window.loadURL('http://localhost:5173')
    window.webContents.openDevTools({ mode: 'detach' })
    return
  }

  await window.loadFile(path.join(__dirname, '..', 'renderer', 'index.html'))
}

app.whenReady().then(async () => {
  await createWindow()

  app.on('activate', async () => {
    if (BrowserWindow.getAllWindows().length === 0) {
      await createWindow()
    }
  })
})

app.on('window-all-closed', () => {
  if (process.platform !== 'darwin') {
    app.quit()
  }
})
