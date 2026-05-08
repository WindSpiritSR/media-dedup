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

import { BrowserWindow } from 'electron'
import { spawn, type ChildProcessByStdio } from 'node:child_process'
import path from 'node:path'
import type { Readable } from 'node:stream'
import readline from 'node:readline'
import type { RuntimeSettings } from './settings.js'

type AnalysisPayload = {
	inputDir: string
	overrides: RuntimeSettings['defaults']
}

type RunnerArgs = {
	payload: AnalysisPayload
	settings: RuntimeSettings
	rootDir: string
	engineDir: string
	window: BrowserWindow | null
}

let activeProcess: ChildProcessByStdio<null, Readable, Readable> | null = null

const ANALYSIS_CHANNELS = {
	STARTED: 'analysis:started',
	PROGRESS: 'analysis:progress',
	LOG: 'analysis:log',
	ERROR: 'analysis:error',
	EXIT: 'analysis:exit',
} as const

function emit(window: BrowserWindow | null, channel: string, payload: unknown) {
	window?.webContents.send(channel, payload)
}

function resolvePythonCommand(settings: RuntimeSettings): string {
	return settings.pythonPath || settings.detected.pythonPath || 'python'
}

function resolveMaybeAbsolute(rootDir: string, candidate: string): string {
	if (!candidate) {
		return candidate
	}
	if (path.isAbsolute(candidate) || candidate.startsWith('\\\\')) {
		return candidate
	}
	return path.resolve(rootDir, candidate)
}

function buildCliArgs(rootDir: string, engineDir: string, payload: AnalysisPayload, settings: RuntimeSettings): string[] {
	const outputDir = resolveMaybeAbsolute(rootDir, settings.outputDir)
	const cacheDir = resolveMaybeAbsolute(rootDir, settings.cacheDir)
	const modelDir = resolveMaybeAbsolute(rootDir, settings.modelDir)
	const scriptPath = path.join(engineDir, 'main.py')
	const args = [
		scriptPath,
		payload.inputDir,
		'--output', outputDir,
		'--interval', String(payload.overrides.interval),
		'--clip-threshold', String(payload.overrides.clipThreshold),
		'--orb-threshold', String(payload.overrides.orbThreshold),
		'--top-k', String(payload.overrides.topK),
		'--batch-size', String(payload.overrides.batchSize),
		'--device', payload.overrides.device,
		'--cache-dir', cacheDir,
		'--model-dir', modelDir,
		'--workers', String(payload.overrides.workers),
		'--min-duration', String(payload.overrides.minDuration),
		'--orb-frames', String(payload.overrides.orbFrames),
		'--progress-jsonl',
	]
	if (payload.overrides.resume) {
		args.push('--resume')
	}
	if (settings.ffmpegPath) {
		args.push('--ffmpeg-path', settings.ffmpegPath)
	}
	if (settings.ffprobePath) {
		args.push('--ffprobe-path', settings.ffprobePath)
	}
	return args
}

export async function startAnalysis({ payload, settings, rootDir, engineDir, window }: RunnerArgs): Promise<{ ok: true }> {
	if (activeProcess) {
		throw new Error('A detection task is already running')
	}

	const pythonCommand = resolvePythonCommand(settings)
	const args = buildCliArgs(rootDir, engineDir, payload, settings)
	const env: Record<string, string> = { ...process.env } as Record<string, string>
	env.PYTHONIOENCODING = 'utf-8'
	env.PYTHONUTF8 = '1'
	env.TQDM_DISABLE = '1'
	if (settings.hfToken) {
		env.HF_TOKEN = settings.hfToken
		env.HUGGING_FACE_HUB_TOKEN = settings.hfToken
	}
	const child = spawn(pythonCommand, args, {
		cwd: rootDir,
		stdio: ['ignore', 'pipe', 'pipe'],
		env,
	})
	activeProcess = child

	const stdoutRl = readline.createInterface({ input: child.stdout })
	stdoutRl.on('line', (line) => {
		const trimmed = line.trim()
		if (!trimmed) return
		try {
			emit(window, ANALYSIS_CHANNELS.PROGRESS, JSON.parse(trimmed) as Record<string, unknown>)
		} catch {
			emit(window, ANALYSIS_CHANNELS.LOG, { source: 'stdout', message: trimmed })
		}
	})

	const stderrRl = readline.createInterface({ input: child.stderr })
	stderrRl.on('line', (line) => {
		const trimmed = line.trim()
		if (trimmed) {
			emit(window, ANALYSIS_CHANNELS.LOG, { source: 'stderr', message: trimmed })
		}
	})

	child.on('error', (error) => {
		emit(window, ANALYSIS_CHANNELS.ERROR, { message: error.message })
		activeProcess = null
	})

	child.on('exit', (code) => {
		emit(window, ANALYSIS_CHANNELS.EXIT, { code: code ?? -1 })
		activeProcess = null
	})

	emit(window, ANALYSIS_CHANNELS.STARTED, {
		pythonCommand,
		inputDir: payload.inputDir,
	})
	return { ok: true }
}

export async function cancelAnalysis(): Promise<{ ok: true }> {
	if (activeProcess) {
		activeProcess.kill()
		activeProcess = null
	}
	return { ok: true }
}