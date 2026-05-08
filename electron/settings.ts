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

import { spawnSync } from 'node:child_process'
import fs from 'node:fs/promises'
import path from 'node:path'

export type RuntimeSettings = {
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

const SETTINGS_FILE = 'config.json'

function detectCommand(command: string): string {
	const tool = process.platform === 'win32' ? 'where.exe' : 'which'
	const result = spawnSync(tool, [command], { encoding: 'utf8' })
	if (result.status !== 0) {
		return ''
	}
	return result.stdout.split(/\r?\n/).map((line) => line.trim()).find(Boolean) ?? ''
}

export function defaultRuntimeSettings(): RuntimeSettings {
	return {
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
			pythonPath: detectCommand('python'),
			ffmpegPath: detectCommand('ffmpeg'),
			ffprobePath: detectCommand('ffprobe'),
		},
	}
}

function mergeSettings(base: RuntimeSettings, incoming?: Partial<RuntimeSettings>): RuntimeSettings {
	if (!incoming) {
		return base
	}
	return {
		...base,
		...incoming,
		defaults: {
			...base.defaults,
			...incoming.defaults,
		},
		detected: {
			...base.detected,
			...incoming.detected,
		},
	}
}

export async function loadRuntimeSettings(configDir: string): Promise<RuntimeSettings> {
	const defaults = defaultRuntimeSettings()
	const filePath = path.join(configDir, SETTINGS_FILE)
	try {
		const raw = await fs.readFile(filePath, 'utf8')
		const parsed = JSON.parse(raw) as Partial<RuntimeSettings>
		const merged = mergeSettings(defaults, parsed)
		return {
			...merged,
			detected: defaults.detected,
		}
	} catch {
		return defaults
	}
}

export async function saveRuntimeSettings(
	configDir: string,
	incoming: Partial<RuntimeSettings>,
): Promise<RuntimeSettings> {
	const current = await loadRuntimeSettings(configDir)
	const merged = mergeSettings(current, incoming)
	const persisted = {
		...merged,
		detected: current.detected,
	}
	await fs.mkdir(configDir, { recursive: true })
	await fs.writeFile(path.join(configDir, SETTINGS_FILE), JSON.stringify(persisted, null, 2), 'utf8')
	return await loadRuntimeSettings(configDir)
}