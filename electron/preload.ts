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

import { contextBridge, ipcRenderer, webUtils } from 'electron'

contextBridge.exposeInMainWorld('electronAPI', {
  platform: process.platform,
  versions: {
    chrome: process.versions.chrome,
    electron: process.versions.electron,
    node: process.versions.node,
  },
  getFilePath: (file: File) => webUtils.getPathForFile(file),
  loadSettings: () => ipcRenderer.invoke('settings:load'),
  saveSettings: (settings: unknown) => ipcRenderer.invoke('settings:save', settings),
  getDefaultSettings: () => ipcRenderer.invoke('settings:defaults'),
  pickFolder: () => ipcRenderer.invoke('dialog:pick-folder'),
  pickFiles: () => ipcRenderer.invoke('dialog:pick-files'),
  listMedia: (rootDir: string) => ipcRenderer.invoke('fs:list-media', rootDir),
  listMediaByPaths: (filePaths: string[]) => ipcRenderer.invoke('fs:list-media-paths', filePaths),
  onListMediaProgress: (listener: (payload: { found: number }) => void) => {
    const wrapped = (_event: unknown, payload: { found: number }) => listener(payload)
    ipcRenderer.on('fs:list-media-progress', wrapped)
    return () => ipcRenderer.removeListener('fs:list-media-progress', wrapped)
  },
  startAnalysis: (payload: unknown) => ipcRenderer.invoke('analysis:start', payload),
  cancelAnalysis: () => ipcRenderer.invoke('analysis:cancel'),
  loadReport: (reportPath: string) => ipcRenderer.invoke('report:load', reportPath),
  processDuplicateGroup: (payload: unknown) => ipcRenderer.invoke('duplicates:process-group', payload),
  openPath: (filePath: string) => ipcRenderer.invoke('shell:open-path', filePath),
  minimizeWindow: () => ipcRenderer.invoke('window:minimize'),
  maximizeWindow: () => ipcRenderer.invoke('window:maximize'),
  closeWindow: () => ipcRenderer.invoke('window:close'),
  isMaximized: () => ipcRenderer.invoke('window:is-maximized'),
  onMaximizedChanged: (listener: (maximized: boolean) => void) => {
    const wrapped = (_event: unknown, maximized: boolean) => listener(maximized)
    ipcRenderer.on('window:maximized-changed', wrapped)
    return () => ipcRenderer.removeListener('window:maximized-changed', wrapped)
  },
  onAnalysisStarted: (listener: (payload: unknown) => void) => {
    const wrapped = (_event: unknown, payload: unknown) => listener(payload)
    ipcRenderer.on('analysis:started', wrapped)
    return () => ipcRenderer.removeListener('analysis:started', wrapped)
  },
  onAnalysisProgress: (listener: (payload: unknown) => void) => {
    const wrapped = (_event: unknown, payload: unknown) => listener(payload)
    ipcRenderer.on('analysis:progress', wrapped)
    return () => ipcRenderer.removeListener('analysis:progress', wrapped)
  },
  onAnalysisLog: (listener: (payload: { source: string; message: string }) => void) => {
    const wrapped = (_event: unknown, payload: { source: string; message: string }) => listener(payload)
    ipcRenderer.on('analysis:log', wrapped)
    return () => ipcRenderer.removeListener('analysis:log', wrapped)
  },
  onAnalysisError: (listener: (payload: unknown) => void) => {
    const wrapped = (_event: unknown, payload: unknown) => listener(payload)
    ipcRenderer.on('analysis:error', wrapped)
    return () => ipcRenderer.removeListener('analysis:error', wrapped)
  },
  onAnalysisExit: (listener: (payload: unknown) => void) => {
    const wrapped = (_event: unknown, payload: unknown) => listener(payload)
    ipcRenderer.on('analysis:exit', wrapped)
    return () => ipcRenderer.removeListener('analysis:exit', wrapped)
  },
})
