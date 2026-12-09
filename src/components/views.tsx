import { Cover } from "@/components/cover";
import { TrackList } from "@/components/track-list";
import { Button } from "@/components/ui/button";
import type { Track } from "@/lib/api";
import {
  artistAlbums,
  searchAll,
  type AlbumGroup,
  type ArtistGroup,
  type GenreGroup,
} from "@/lib/library";
import { ArrowLeft, Disc3, FolderPlus, Loader2, Play, Shuffle, Tag, UserRound } from "lucide-react";

export interface ViewActions {
  play: (tracks: Track[], start: number) => void;
  playShuffled: (tracks: Track[]) => void;
  enqueue: (tracks: Track[]) => void;
  openAlbum: (key: string) => void;
  openArtist: (name: string) => void;
  openGenre: (name: string) => void;
  back: () => void;
  canGoBack: boolean;
}

interface ListProps {
  currentId?: number | null;
  playing?: boolean;
  actions: ViewActions;
}

const GRID =
  "grid grid-cols-3 gap-3 sm:grid-cols-4 md:grid-cols-5 xl:grid-cols-6 2xl:grid-cols-8";

function BackButton({ actions }: { actions: ViewActions }) {
  if (!actions.canGoBack) return null;
  return (
    <Button
      variant="ghost"
      size="xs"
      className="-ml-1.5 h-6 gap-1 px-1.5 text-[11px] text-muted-foreground"
      onClick={actions.back}
    >
      <ArrowLeft className="size-3.5" />
      返回
    </Button>
  );
}

function PlayButtons({ tracks, actions }: { tracks: Track[]; actions: ViewActions }) {
  return (
    <div className="flex shrink-0 items-center gap-1.5">
      <Button size="xs" disabled={!tracks.length} onClick={() => actions.play(tracks, 0)}>
        <Play /> 播放全部
      </Button>
      <Button
        size="xs"
        variant="secondary"
        disabled={!tracks.length}
        onClick={() => actions.playShuffled(tracks)}
      >
        <Shuffle /> 随机播放
      </Button>
    </div>
  );
}

function AlbumCard({ album, actions }: { album: AlbumGroup; actions: ViewActions }) {
  return (
    <button className="group text-left" onClick={() => actions.openAlbum(album.key)}>
      <Cover
        cover={album.cover}
        name={album.title}
        className="aspect-square w-full rounded-md shadow-sm transition-transform group-hover:scale-[1.02]"
      />
      <div className="mt-1.5 truncate text-xs font-medium">{album.title}</div>
      <div className="truncate text-[11px] text-muted-foreground">{album.artist}</div>
    </button>
  );
}

export function TracksView({ tracks, currentId, playing, actions }: ListProps & { tracks: Track[] }) {
  return (
    <div className="pt-2">
      <TrackList
        tracks={tracks}
        currentId={currentId}
        playing={playing}
        onPlay={actions.play}
        onEnqueue={actions.enqueue}
        showGenre
      />
    </div>
  );
}

export function AlbumsView({
  albums,
  actions,
}: {
  albums: AlbumGroup[];
  actions: ViewActions;
}) {
  return (
    <div className="pt-2">
      {albums.length === 0 ? (
        <div className="py-12 text-center text-xs text-muted-foreground">没有专辑</div>
      ) : (
        <div className={GRID}>
          {albums.map((a) => (
            <AlbumCard key={a.key} album={a} actions={actions} />
          ))}
        </div>
      )}
    </div>
  );
}

export function AlbumDetailView({
  album,
  currentId,
  playing,
  actions,
}: ListProps & { album: AlbumGroup }) {
  return (
    <div className="space-y-4 pb-3">
      <div className="pt-1">
        <BackButton actions={actions} />
      </div>
      <div className="flex items-end gap-4">
        <Cover
          cover={album.cover}
          name={album.title}
          className="size-36 shrink-0 rounded-lg shadow-lg"
        />
        <div className="min-w-0">
          <div className="text-[11px] tracking-wider text-muted-foreground">专辑</div>
          <h1 className="truncate text-2xl font-bold tracking-tight">{album.title}</h1>
          <div className="mt-0.5 text-xs text-muted-foreground">
            <button
              className="hover:text-foreground hover:underline"
              onClick={() => actions.openArtist(album.artist)}
            >
              {album.artist}
            </button>
            <span> · {album.tracks.length} 首</span>
          </div>
          <div className="mt-2.5">
            <PlayButtons tracks={album.tracks} actions={actions} />
          </div>
        </div>
      </div>
      <TrackList
        tracks={album.tracks}
        currentId={currentId}
        playing={playing}
        onPlay={actions.play}
        onEnqueue={actions.enqueue}
        showArtist={false}
        showAlbum={false}
      />
    </div>
  );
}

export function ArtistsView({
  artists,
  actions,
}: {
  artists: ArtistGroup[];
  actions: ViewActions;
}) {
  return (
    <div className="pt-2">
      {artists.length === 0 ? (
        <div className="py-12 text-center text-xs text-muted-foreground">没有艺术家</div>
      ) : (
        <div className={GRID}>
          {artists.map((a) => (
            <button
              key={a.name}
              onClick={() => actions.openArtist(a.name)}
              className="group text-center"
            >
              <div className="flex aspect-square w-full items-center justify-center">
                <div className="grid size-[80%] place-items-center rounded-full bg-muted transition-colors group-hover:bg-accent/60">
                  <UserRound className="size-1/3 text-muted-foreground" />
                </div>
              </div>
              <div className="mt-1 truncate text-xs font-medium">{a.name}</div>
              <div className="truncate text-[11px] text-muted-foreground">
                {a.albumCount} 专辑 · {a.tracks.length} 首
              </div>
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

export function ArtistDetailView({
  artist,
  albums,
  currentId,
  playing,
  actions,
}: ListProps & { artist: ArtistGroup; albums: AlbumGroup[] }) {
  const ownAlbums = artistAlbums(albums, artist.name);
  return (
    <div className="space-y-4 pb-3">
      <div className="pt-1">
        <BackButton actions={actions} />
      </div>
      <div className="flex items-end justify-between">
        <div className="flex items-center gap-3">
          <div className="grid size-14 place-items-center rounded-full bg-muted shadow-md">
            <UserRound className="size-6 text-muted-foreground" />
          </div>
          <div>
            <div className="text-[11px] tracking-wider text-muted-foreground">艺术家</div>
            <h1 className="text-2xl font-bold tracking-tight">{artist.name}</h1>
            <div className="text-[11px] text-muted-foreground">
              {ownAlbums.length} 张专辑 · {artist.tracks.length} 首
            </div>
          </div>
        </div>
        <PlayButtons tracks={artist.tracks} actions={actions} />
      </div>
      {ownAlbums.length > 0 && (
        <div className={GRID}>
          {ownAlbums.map((a) => (
            <AlbumCard key={a.key} album={a} actions={actions} />
          ))}
        </div>
      )}
      <TrackList
        tracks={artist.tracks}
        currentId={currentId}
        playing={playing}
        onPlay={actions.play}
        onEnqueue={actions.enqueue}
      />
    </div>
  );
}

export function GenresView({
  genres,
  actions,
}: {
  genres: GenreGroup[];
  actions: ViewActions;
}) {
  return (
    <div className="pt-2">
      {genres.length === 0 ? (
        <div className="py-12 text-center text-xs text-muted-foreground">没有流派</div>
      ) : (
        <div className="grid grid-cols-2 gap-2 sm:grid-cols-3 md:grid-cols-4 xl:grid-cols-5 2xl:grid-cols-6">
          {genres.map((g) => (
            <button
              key={g.name}
              onClick={() => actions.openGenre(g.name)}
              className="group flex items-center gap-2 rounded-lg border bg-card/40 p-2 text-left transition-colors hover:bg-accent/50"
            >
              <div className="grid size-8 shrink-0 place-items-center rounded-md bg-muted">
                <Tag className="size-3.5 text-muted-foreground" />
              </div>
              <div className="min-w-0">
                <div className="truncate text-xs font-medium">{g.name}</div>
                <div className="text-[11px] text-muted-foreground">{g.tracks.length} 首</div>
              </div>
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

export function GenreDetailView({
  genre,
  currentId,
  playing,
  actions,
}: ListProps & { genre: GenreGroup }) {
  return (
    <div className="space-y-3 pb-3">
      <div className="pt-1">
        <BackButton actions={actions} />
      </div>
      <div className="flex items-end justify-between">
        <div>
          <div className="text-[11px] tracking-wider text-muted-foreground">流派</div>
          <h1 className="text-2xl font-bold tracking-tight">{genre.name}</h1>
          <p className="text-[11px] text-muted-foreground">{genre.tracks.length} 首曲目</p>
        </div>
        <PlayButtons tracks={genre.tracks} actions={actions} />
      </div>
      <TrackList
        tracks={genre.tracks}
        currentId={currentId}
        playing={playing}
        onPlay={actions.play}
        onEnqueue={actions.enqueue}
        showAlbum
      />
    </div>
  );
}

export function SearchView({
  tracks,
  query,
  currentId,
  playing,
  actions,
}: ListProps & {
  tracks: Track[];
  query: string;
}) {
  const result = searchAll(tracks, query);
  return (
    <div className="space-y-6 pt-2 pb-3">
      {result.tracks.length + result.albums.length + result.artists.length === 0 && (
        <div className="py-12 text-center text-xs text-muted-foreground">没有匹配的结果</div>
      )}
      {result.artists.length > 0 && (
        <section className="space-y-1.5">
          <h2 className="text-[11px] font-semibold text-muted-foreground">艺术家</h2>
          <div className="flex flex-wrap gap-1.5">
            {result.artists.map((a) => (
              <Button
                key={a.name}
                variant="secondary"
                size="xs"
                onClick={() => actions.openArtist(a.name)}
              >
                <UserRound /> {a.name}
              </Button>
            ))}
          </div>
        </section>
      )}
      {result.albums.length > 0 && (
        <section className="space-y-2">
          <h2 className="text-[11px] font-semibold text-muted-foreground">专辑</h2>
          <div className={GRID}>
            {result.albums.map((a) => (
              <AlbumCard key={a.key} album={a} actions={actions} />
            ))}
          </div>
        </section>
      )}
      {result.tracks.length > 0 && (
        <section className="space-y-1.5">
          <h2 className="text-[11px] font-semibold text-muted-foreground">曲目</h2>
          <TrackList
            tracks={result.tracks}
            currentId={currentId}
            playing={playing}
            onPlay={actions.play}
            onEnqueue={actions.enqueue}
            showGenre
          />
        </section>
      )}
    </div>
  );
}

export function LibraryEmpty({
  hasFolders,
  scanning,
  onPickFolder,
}: {
  hasFolders: boolean;
  scanning: boolean;
  onPickFolder: () => void;
}) {
  return (
    <div className="flex h-full flex-col items-center justify-center gap-3 py-20 text-center">
      {scanning ? (
        <>
          <Loader2 className="size-6 animate-spin text-muted-foreground" />
          <p className="text-xs text-muted-foreground">正在扫描音乐文件夹…</p>
        </>
      ) : (
        <>
          <div className="grid size-12 place-items-center rounded-xl bg-muted">
            <Disc3 className="size-6 text-muted-foreground" />
          </div>
          <div>
            <h1 className="text-lg font-semibold">
              {hasFolders ? "没有找到音频文件" : "还没有音乐"}
            </h1>
            <p className="mt-1 text-xs text-muted-foreground">
              {hasFolders
                ? "当前文件夹中没有可播放的音频，或它们在扫描时被跳过了。"
                : "选择一个音乐文件夹，Localplayer 会扫描其中的曲目并建立曲库。"}
            </p>
          </div>
          <Button size="sm" onClick={onPickFolder}>
            <FolderPlus /> {hasFolders ? "添加其他文件夹" : "选择音乐文件夹"}
          </Button>
        </>
      )}
    </div>
  );
}
