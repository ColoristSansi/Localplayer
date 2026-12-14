import type { Track } from "./api";

export interface AlbumGroup {
  key: string;
  title: string;
  artist: string;
  cover: string | null;
  tracks: Track[];
}

export interface ArtistGroup {
  name: string;
  tracks: Track[];
  albumCount: number;
}

export interface GenreGroup {
  name: string;
  tracks: Track[];
}

export function albumKey(t: Track): string {
  return `${t.album_artist}\u0000${t.album}`;
}

function albumOrder(a: Track, b: Track): number {
  return (
    (a.disc_no ?? 0) - (b.disc_no ?? 0) ||
    (a.track_no ?? 0) - (b.track_no ?? 0) ||
    a.title.localeCompare(b.title, "zh-CN")
  );
}

export function groupAlbums(tracks: Track[]): AlbumGroup[] {
  const map = new Map<string, AlbumGroup>();
  for (const t of tracks) {
    const key = albumKey(t);
    let g = map.get(key);
    if (!g) {
      g = { key, title: t.album, artist: t.album_artist, cover: t.cover, tracks: [] };
      map.set(key, g);
    }
    if (!g.cover && t.cover) g.cover = t.cover;
    g.tracks.push(t);
  }
  const list = [...map.values()];
  for (const g of list) g.tracks.sort(albumOrder);
  list.sort(
    (a, b) => a.artist.localeCompare(b.artist, "zh-CN") || a.title.localeCompare(b.title, "zh-CN"),
  );
  return list;
}

export function groupArtists(tracks: Track[]): ArtistGroup[] {
  const map = new Map<string, ArtistGroup>();
  for (const t of tracks) {
    let g = map.get(t.artist);
    if (!g) {
      g = { name: t.artist, tracks: [], albumCount: 0 };
      map.set(t.artist, g);
    }
    g.tracks.push(t);
  }
  const list = [...map.values()];
  for (const g of list) {
    g.albumCount = new Set(g.tracks.map(albumKey)).size;
  }
  list.sort((a, b) => a.name.localeCompare(b.name, "zh-CN"));
  return list;
}

export function groupGenres(tracks: Track[]): GenreGroup[] {
  const map = new Map<string, GenreGroup>();
  for (const t of tracks) {
    let g = map.get(t.genre);
    if (!g) {
      g = { name: t.genre, tracks: [] };
      map.set(t.genre, g);
    }
    g.tracks.push(t);
  }
  const list = [...map.values()];
  list.sort((a, b) => a.name.localeCompare(b.name, "zh-CN"));
  return list;
}

export function artistAlbums(albums: AlbumGroup[], name: string): AlbumGroup[] {
  return albums.filter((a) => a.artist === name || a.tracks.some((t) => t.artist === name));
}

/** 详情页就地过滤：标题、艺术家、专辑、流派、路径，大小写不敏感 */
export function filterTracks<T extends Track>(tracks: T[], query: string): T[] {
  const q = query.trim().toLowerCase();
  if (!q) return tracks;
  return tracks.filter((t) =>
    [t.title, t.artist, t.album, t.genre, t.path].some((s) => s.toLowerCase().includes(q)),
  );
}

export function searchAll(tracks: Track[], query: string) {
  const q = query.trim().toLowerCase();
  if (!q) return { tracks: [] as Track[], albums: [] as AlbumGroup[], artists: [] as ArtistGroup[] };
  const match = (s: string) => s.toLowerCase().includes(q);
  const matchedTracks = tracks.filter(
    (t) => match(t.title) || match(t.artist) || match(t.album) || match(t.genre),
  );
  const albums = groupAlbums(matchedTracks);
  const artistNames = new Set(
    tracks.filter((t) => match(t.artist)).map((t) => t.artist),
  );
  const artists = groupArtists(tracks).filter((a) => artistNames.has(a.name));
  return { tracks: matchedTracks, albums, artists };
}
