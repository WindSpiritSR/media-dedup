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

import { shell } from 'electron'
import fs from 'node:fs/promises'

type ReportData = {
	meta?: {
		scan_dir?: string
		scan_time?: string
	}
	summary: {
		total_videos: number
		duplicate_pairs: number
		high_confidence: number
		medium_confidence: number
		processing_time_seconds: number
	}
	duplicate_groups: Array<{
		group_id: number
		confidence: 'high' | 'medium' | 'low'
		clip_similarity: number
		orb_match_rate: number
		videos: string[]
	}>
}

type ProcessDuplicatePayload = {
	keepPaths: string[]
	deletePaths: string[]
	deleteMode: 'trash' | 'permanent'
	allowDeleteFallback: boolean
}

export async function loadReportFile(reportPath: string): Promise<ReportData> {
	const raw = await fs.readFile(reportPath, 'utf8')
	return JSON.parse(raw) as ReportData
}

async function deleteOne(
	filePath: string,
	deleteMode: 'trash' | 'permanent',
	allowDeleteFallback: boolean,
): Promise<{ path: string; ok: boolean; message?: string }> {
	try {
		if (deleteMode === 'trash') {
			await shell.trashItem(filePath)
			return { path: filePath, ok: true }
		}
		await fs.rm(filePath, { force: true })
		return { path: filePath, ok: true }
	} catch (error) {
		if (deleteMode === 'trash' && allowDeleteFallback) {
			try {
				await fs.rm(filePath, { force: true })
				return { path: filePath, ok: true, message: 'Fell back to permanent deletion after recycle bin failed' }
			} catch (fallbackError) {
				return { path: filePath, ok: false, message: fallbackError instanceof Error ? fallbackError.message : String(fallbackError) }
			}
		}
		return { path: filePath, ok: false, message: error instanceof Error ? error.message : String(error) }
	}
}

export async function processDuplicateGroup(payload: ProcessDuplicatePayload) {
	const results = []
	for (const filePath of payload.deletePaths) {
		results.push(await deleteOne(filePath, payload.deleteMode, payload.allowDeleteFallback))
	}
	return {
		keepPaths: payload.keepPaths,
		results,
	}
}