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

export type FileCategory = 'video' | 'audio' | 'image'

export const FILE_TYPE_MAP: Record<FileCategory, { extensions: string[] }> = {
  video: {
    extensions: [
      '.mp4', '.mkv', '.avi', '.mov', '.flv', '.wmv', '.webm', '.ts', '.m4v',
      '.mpg', '.mpeg', '.3gp', '.vob', '.rm', '.rmvb', '.asf',
    ],
  },
  audio: {
    extensions: [
      '.mp3', '.wav', '.flac', '.aac', '.ogg', '.wma', '.m4a', '.opus', '.ape', '.alac',
    ],
  },
  image: {
    extensions: [
      '.jpg', '.jpeg', '.png', '.gif', '.bmp', '.webp', '.tiff', '.svg', '.ico',
      '.heic', '.heif', '.avif',
    ],
  },
}

export const ALL_EXTENSIONS: ReadonlySet<string> = new Set(
  Object.values(FILE_TYPE_MAP).flatMap((cat) => cat.extensions),
)

export function getCategoryByExtension(ext: string): FileCategory | null {
  const lower = ext.toLowerCase()
  for (const [category, info] of Object.entries(FILE_TYPE_MAP)) {
    if (info.extensions.includes(lower)) {
      return category as FileCategory
    }
  }
  return null
}
