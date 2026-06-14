import React, { FormEvent, type ReactNode, useEffect, useMemo, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { ArrowLeft, Copy, Heart, Loader2, Send, Share2, ShieldCheck, Sparkles, X } from 'lucide-react';
import './styles.css';
import { copyText, shareIdea, shareText } from './share';

type Idea = {
  id: number;
  content: string;
  like_count: number;
  status: string;
  created_at: string;
  liked: boolean;
};

type IdeaList = {
  items: Idea[];
  next_cursor?: string | null;
};

type LikeResult = {
  id: number;
  like_count: number;
  liked: boolean;
};

type ApiError = {
  error?: string;
};

const MAX_CONTENT = 500;

async function requestJson<T>(input: RequestInfo | URL, init?: RequestInit): Promise<T> {
  const response = await fetch(input, {
    credentials: 'same-origin',
    headers: {
      'Content-Type': 'application/json',
      ...(init?.headers ?? {}),
    },
    ...init,
  });
  const data = (await response.json().catch(() => ({}))) as T & ApiError;
  if (!response.ok) {
    throw new Error(data.error || '请求失败，请稍后再试');
  }
  return data;
}

function formatDate(value: string): string {
  return new Intl.DateTimeFormat('zh-CN', {
    month: '2-digit',
    day: '2-digit',
    hour: '2-digit',
    minute: '2-digit',
  }).format(new Date(value));
}

function parseIdeaId(pathname: string): number | null {
  const match = pathname.match(/^\/ideas\/(\d+)\/?$/);
  if (!match) return null;
  const id = Number(match[1]);
  return Number.isSafeInteger(id) && id > 0 ? id : null;
}

async function likeIdeaRequest(id: number): Promise<LikeResult> {
  return requestJson<LikeResult>(`/api/ideas/${id}/like`, { method: 'POST' });
}

function applyLikeResult(idea: Idea, result: LikeResult): Idea {
  return idea.id === result.id ? { ...idea, like_count: result.like_count, liked: result.liked } : idea;
}

function App() {
  const [routePath, setRoutePath] = useState(window.location.pathname);
  const [content, setContent] = useState('');
  const [topIdeas, setTopIdeas] = useState<Idea[]>([]);
  const [latestIdeas, setLatestIdeas] = useState<Idea[]>([]);
  const [nextCursor, setNextCursor] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [loadingMore, setLoadingMore] = useState(false);
  const [submitting, setSubmitting] = useState(false);
  const [likingId, setLikingId] = useState<number | null>(null);
  const [shareCard, setShareCard] = useState<Idea | null>(null);
  const [message, setMessage] = useState('');
  const [error, setError] = useState('');

  const detailIdeaId = useMemo(() => parseIdeaId(routePath), [routePath]);
  const remaining = MAX_CONTENT - content.length;
  const canSubmit = content.trim().length >= 5 && content.length <= MAX_CONTENT && !submitting;
  const newestIdeaId = useMemo(() => latestIdeas[0]?.id, [latestIdeas]);

  useEffect(() => {
    const syncRoute = () => setRoutePath(window.location.pathname);
    window.addEventListener('popstate', syncRoute);
    return () => window.removeEventListener('popstate', syncRoute);
  }, []);

  useEffect(() => {
    if (detailIdeaId === null) {
      void loadInitial();
    }
  }, [detailIdeaId]);

  function navigateHome() {
    window.history.pushState(null, '', '/');
    setRoutePath('/');
  }

  async function loadInitial() {
    setLoading(true);
    setError('');
    try {
      const [top, latest] = await Promise.all([
        requestJson<{ items: Idea[] }>('/api/ideas/top?limit=20'),
        requestJson<IdeaList>('/api/ideas?limit=20'),
      ]);
      setTopIdeas(top.items);
      setLatestIdeas(latest.items);
      setNextCursor(latest.next_cursor ?? null);
    } catch (err) {
      setError(err instanceof Error ? err.message : '加载失败');
    } finally {
      setLoading(false);
    }
  }

  async function submitIdea(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!canSubmit) return;
    setSubmitting(true);
    setError('');
    setMessage('');
    try {
      const idea = await requestJson<Idea>('/api/ideas', {
        method: 'POST',
        body: JSON.stringify({ content }),
      });
      setContent('');
      setMessage('已发布，正在等待更多支持。');
      setLatestIdeas((items) => [idea, ...items.filter((item) => item.id !== idea.id)]);
      setTopIdeas((items) => [idea, ...items].sort(sortTop).slice(0, 20));
    } catch (err) {
      setError(err instanceof Error ? err.message : '发布失败');
    } finally {
      setSubmitting(false);
    }
  }

  async function likeIdea(id: number) {
    if (likingId !== null) return;
    setLikingId(id);
    setError('');
    try {
      const result = await likeIdeaRequest(id);
      setLatestIdeas((items) => items.map((item) => applyLikeResult(item, result)));
      setTopIdeas((items) => items.map((item) => applyLikeResult(item, result)).sort(sortTop).slice(0, 20));
    } catch (err) {
      setError(err instanceof Error ? err.message : '支持失败');
    } finally {
      setLikingId(null);
    }
  }

  async function shareFromHome(idea: Idea) {
    setError('');
    setMessage('');
    try {
      const result = await shareIdea(idea);
      if (result.status === 'manual') {
        setShareCard(idea);
        setMessage(result.message);
      } else if (result.status !== 'cancelled') {
        setMessage(result.message);
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : '分享失败，请稍后再试');
      setShareCard(idea);
    }
  }

  async function loadMore() {
    if (!nextCursor || loadingMore) return;
    setLoadingMore(true);
    setError('');
    try {
      const page = await requestJson<IdeaList>(`/api/ideas?limit=20&cursor=${encodeURIComponent(nextCursor)}`);
      setLatestIdeas((items) => {
        const seen = new Set(items.map((item) => item.id));
        return [...items, ...page.items.filter((item) => !seen.has(item.id))];
      });
      setNextCursor(page.next_cursor ?? null);
    } catch (err) {
      setError(err instanceof Error ? err.message : '加载失败');
    } finally {
      setLoadingMore(false);
    }
  }

  if (detailIdeaId !== null) {
    return (
      <PageFrame>
        <IdeaDetailPage ideaId={detailIdeaId} onBack={navigateHome} />
      </PageFrame>
    );
  }

  return (
    <PageFrame>
      {shareCard && (
        <ShareCardModal
          idea={shareCard}
          onClose={() => setShareCard(null)}
          onCopied={(copyMessage) => {
            setMessage(copyMessage);
            setError('');
          }}
        />
      )}
      <div className="grid flex-1 gap-8 py-8 lg:grid-cols-[minmax(0,0.95fr)_minmax(360px,0.55fr)]">
        <section className="space-y-8">
          <form onSubmit={submitIdea} className="rounded-[8px] bg-white p-5 shadow-sm ring-1 ring-black/6 sm:p-6">
            <div className="flex items-start gap-3">
              <div className="mt-1 flex h-10 w-10 shrink-0 items-center justify-center rounded-full bg-[#113b32] text-white">
                <Sparkles size={18} />
              </div>
              <div className="min-w-0 flex-1">
                <label htmlFor="idea" className="block text-lg font-semibold">
                  写下此刻最值得被支持的想法
                </label>
                <p className="mt-1 text-sm text-[#6f675c]">内容通过安全审核后公开展示；不需要注册。</p>
              </div>
            </div>

            <textarea
              id="idea"
              value={content}
              onChange={(event) => setContent(event.target.value)}
              placeholder="例如：对本网站有什么建议也可以发出来让大家评一评"
              className="mt-5 min-h-36 w-full resize-y rounded-[8px] border border-black/10 bg-[#fbfaf7] px-4 py-3 text-base leading-7 outline-none transition focus:border-[#113b32] focus:bg-white focus:ring-4 focus:ring-[#113b32]/10"
              maxLength={MAX_CONTENT}
            />

            <div className="mt-4 flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
              <span className={remaining < 0 ? 'text-sm text-red-600' : 'text-sm text-[#766e62]'}>
                {content.trim().length < 5 ? '至少 5 个字' : `还可输入 ${remaining} 字`}
              </span>
              <button
                type="submit"
                disabled={!canSubmit}
                className="inline-flex h-11 items-center justify-center gap-2 rounded-[8px] bg-[#113b32] px-5 text-sm font-medium text-white transition hover:bg-[#0d2d27] disabled:cursor-not-allowed disabled:bg-[#c7c1b7]"
              >
                {submitting ? <Loader2 className="animate-spin" size={17} /> : <Send size={17} />}
                发布想法
              </button>
            </div>
          </form>

          <StatusMessage message={message} error={error} />

          <section>
            <div className="mb-4 flex items-end justify-between gap-4">
              <div>
                <h2 className="text-xl font-semibold">最新想法</h2>
                <p className="mt-1 text-sm text-[#6f675c]">按发布时间展示，持续加载更多。</p>
              </div>
              {newestIdeaId && <span className="text-xs text-[#8a8174]">最新 #{newestIdeaId}</span>}
            </div>

            <IdeaFeed
              ideas={latestIdeas}
              loading={loading}
              likingId={likingId}
              onLike={likeIdea}
              onShare={shareFromHome}
              emptyText="还没有公开想法。"
            />

            <div className="mt-5 flex justify-center">
              <button
                type="button"
                onClick={loadMore}
                disabled={!nextCursor || loadingMore}
                className="h-10 rounded-[8px] border border-black/10 bg-white px-5 text-sm text-[#28231c] transition hover:border-[#113b32] disabled:cursor-not-allowed disabled:text-[#9f978d]"
              >
                {loadingMore ? '加载中...' : nextCursor ? '加载更多' : '已无更多'}
              </button>
            </div>
          </section>
        </section>

        <aside className="lg:sticky lg:top-8 lg:self-start">
          <div className="rounded-[8px] bg-[#181713] p-5 text-white shadow-sm sm:p-6">
            <div className="flex items-center justify-between gap-4">
              <div>
                <h2 className="text-xl font-semibold">支持 Top20</h2>
                <p className="mt-1 text-sm text-white/62">被最多人按下支持的想法。</p>
              </div>
              <Heart className="text-[#d6ff6b]" size={22} />
            </div>

            <div className="mt-5 space-y-3">
              <IdeaFeed
                ideas={topIdeas}
                loading={loading}
                likingId={likingId}
                onLike={likeIdea}
                onShare={shareFromHome}
                compact
                emptyText="Top20 等待第一条想法。"
              />
            </div>
          </div>
        </aside>
      </div>
    </PageFrame>
  );
}

function PageFrame({ children }: { children: ReactNode }) {
  return (
    <main className="min-h-screen bg-[#f7f6f2] text-[#161616]">
      <section className="mx-auto flex min-h-screen w-full max-w-7xl flex-col px-5 py-5 sm:px-8 lg:px-10">
        <header className="flex items-center justify-between border-b border-black/10 pb-5">
          <div>
            <p className="text-sm uppercase tracking-[0.24em] text-[#7c6f5e]">Firm</p>
            <h1 className="mt-1 text-2xl font-semibold sm:text-3xl">说出想法，获取支持，坚定信念</h1>
          </div>
          <div className="hidden items-center gap-2 rounded-full bg-white/80 px-4 py-2 text-sm text-[#5d5549] shadow-sm ring-1 ring-black/5 sm:flex">
            <ShieldCheck size={17} />
            匿名发布 · 自动审核
          </div>
        </header>
        {children}
      </section>
    </main>
  );
}

function IdeaDetailPage({ ideaId, onBack }: { ideaId: number; onBack: () => void }) {
  const [idea, setIdea] = useState<Idea | null>(null);
  const [loading, setLoading] = useState(true);
  const [liking, setLiking] = useState(false);
  const [shareCard, setShareCard] = useState<Idea | null>(null);
  const [message, setMessage] = useState('');
  const [error, setError] = useState('');

  useEffect(() => {
    let active = true;
    setLoading(true);
    setError('');
    setMessage('');
    void requestJson<Idea>(`/api/ideas/${ideaId}`)
      .then((item) => {
        if (active) setIdea(item);
      })
      .catch((err) => {
        if (active) {
          setIdea(null);
          setError(err instanceof Error ? err.message : '想法不存在');
        }
      })
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => {
      active = false;
    };
  }, [ideaId]);

  async function likeCurrentIdea() {
    if (!idea || liking || idea.liked) return;
    setLiking(true);
    setError('');
    try {
      const result = await likeIdeaRequest(idea.id);
      setIdea((current) => (current ? applyLikeResult(current, result) : current));
    } catch (err) {
      setError(err instanceof Error ? err.message : '支持失败');
    } finally {
      setLiking(false);
    }
  }

  async function shareCurrentIdea() {
    if (!idea) return;
    setError('');
    setMessage('');
    try {
      const result = await shareIdea(idea);
      if (result.status === 'manual') {
        setShareCard(idea);
        setMessage(result.message);
      } else if (result.status !== 'cancelled') {
        setMessage(result.message);
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : '分享失败，请稍后再试');
      setShareCard(idea);
    }
  }

  return (
    <section className="mx-auto w-full max-w-3xl py-8">
      {shareCard && (
        <ShareCardModal
          idea={shareCard}
          onClose={() => setShareCard(null)}
          onCopied={(copyMessage) => {
            setMessage(copyMessage);
            setError('');
          }}
        />
      )}
      <button
        type="button"
        onClick={onBack}
        className="inline-flex h-10 items-center gap-2 rounded-[8px] border border-black/10 bg-white px-3 text-sm text-[#28231c] transition hover:border-[#113b32]"
      >
        <ArrowLeft size={16} />
        返回首页
      </button>

      <StatusMessage message={message} error={error} />

      {loading && (
        <div className="mt-6 flex h-40 items-center justify-center rounded-[8px] bg-white text-[#6f675c] shadow-sm ring-1 ring-black/6">
          <Loader2 className="mr-2 animate-spin" size={18} />
          加载中
        </div>
      )}

      {!loading && !idea && (
        <div className="mt-6 rounded-[8px] bg-white p-6 text-[#6f675c] shadow-sm ring-1 ring-black/6">
          这条想法不存在，或尚未公开。
        </div>
      )}

      {!loading && idea && (
        <article className="mt-6 rounded-[8px] bg-white p-5 shadow-sm ring-1 ring-black/6 sm:p-6">
          <div className="mb-3 flex items-center gap-2 text-xs text-[#8a8174]">
            <span>想法 #{idea.id}</span>
            <span>{formatDate(idea.created_at)}</span>
          </div>
          <p className="text-lg leading-8 text-[#26221c]">{idea.content}</p>
          <div className="mt-5 flex flex-wrap items-center gap-2">
            <button
              type="button"
              onClick={likeCurrentIdea}
              disabled={idea.liked || liking}
              className="inline-flex h-10 items-center gap-1 rounded-[8px] border border-black/10 bg-[#fbfaf7] px-3 text-sm transition hover:border-[#113b32] disabled:cursor-not-allowed disabled:bg-[#edf5df] disabled:text-[#476b10]"
              aria-label={idea.liked ? '已支持' : '支持这个想法'}
              title={idea.liked ? '已支持' : '支持这个想法'}
            >
              {liking ? <Loader2 className="animate-spin" size={16} /> : <Heart size={16} fill={idea.liked ? 'currentColor' : 'none'} />}
              {idea.like_count}
            </button>
            <button
              type="button"
              onClick={shareCurrentIdea}
              className="inline-flex h-10 items-center gap-2 rounded-[8px] border border-black/10 bg-[#fbfaf7] px-3 text-sm transition hover:border-[#113b32]"
              aria-label="分享这个想法"
              title="分享这个想法"
            >
              <Share2 size={16} />
              分享
            </button>
          </div>
        </article>
      )}
    </section>
  );
}

function StatusMessage({ message, error }: { message: string; error: string }) {
  if (!message && !error) return null;
  return (
    <div
      className={`mt-4 rounded-[8px] px-4 py-3 text-sm ${
        error ? 'bg-red-50 text-red-700 ring-1 ring-red-200' : 'bg-emerald-50 text-emerald-800 ring-1 ring-emerald-200'
      }`}
    >
      {error || message}
    </div>
  );
}

function ShareCardModal({
  idea,
  onClose,
  onCopied,
}: {
  idea: Idea;
  onClose: () => void;
  onCopied: (message: string) => void;
}) {
  const url = `${window.location.origin}/ideas/${idea.id}`;
  const qrUrl = `https://api.qrserver.com/v1/create-qr-code/?size=180x180&margin=14&data=${encodeURIComponent(url)}`;

  async function copyShareLink() {
    const copied = await copyText(url);
    onCopied(copied === 'copied' ? '链接已复制，可以粘贴到微信聊天或朋友圈。' : `复制受限，请手动复制链接：${url}`);
  }

  return (
    <div className="fixed inset-0 z-50 flex items-end bg-black/42 px-4 py-4 sm:items-center sm:justify-center" role="dialog" aria-modal="true" aria-label="分享卡片">
      <div className="w-full max-w-md rounded-[8px] bg-[#fdfcf8] p-5 shadow-2xl ring-1 ring-black/10 sm:p-6">
        <div className="flex items-start justify-between gap-4">
          <div>
            <p className="text-xs uppercase tracking-[0.24em] text-[#7c6f5e]">Firm Share</p>
            <h2 className="mt-1 text-xl font-semibold text-[#161616]">分享这条想法</h2>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="inline-flex h-10 w-10 shrink-0 items-center justify-center rounded-[8px] border border-black/10 bg-white text-[#28231c] transition hover:border-[#113b32]"
            aria-label="关闭分享卡片"
            title="关闭分享卡片"
          >
            <X size={17} />
          </button>
        </div>

        <div className="mt-5 rounded-[8px] border border-black/10 bg-white p-4">
          <div className="mb-2 flex items-center gap-2 text-xs text-[#8a8174]">
            <span>想法 #{idea.id}</span>
            <span>{formatDate(idea.created_at)}</span>
          </div>
          <p className="text-base leading-7 text-[#26221c]">{shareText(idea.content)}</p>
          <div className="mt-4 flex items-center gap-2 text-sm text-[#5d5549]">
            <Heart size={15} />
            {idea.like_count} 人支持
          </div>
        </div>

        <div className="mt-5 grid gap-4 sm:grid-cols-[180px_minmax(0,1fr)] sm:items-center">
          <img
            src={qrUrl}
            alt="分享二维码"
            className="mx-auto h-[180px] w-[180px] rounded-[8px] border border-black/10 bg-white p-2"
          />
          <div className="min-w-0">
            <p className="text-sm leading-6 text-[#5d5549]">扫码打开，或复制链接发到微信聊天与朋友圈。</p>
            <div className="mt-3 break-all rounded-[8px] bg-[#efede6] px-3 py-2 text-xs leading-5 text-[#4d463c]">{url}</div>
          </div>
        </div>

        <div className="mt-5 flex flex-col gap-2 sm:flex-row">
          <button
            type="button"
            onClick={copyShareLink}
            className="inline-flex min-h-[44px] flex-1 items-center justify-center gap-2 rounded-[8px] bg-[#113b32] px-4 py-2 text-sm font-medium text-white transition hover:bg-[#0d2d27]"
          >
            <Copy size={16} />
            复制链接
          </button>
          <button
            type="button"
            onClick={onClose}
            className="inline-flex min-h-[44px] flex-1 items-center justify-center rounded-[8px] border border-black/10 bg-white px-4 py-2 text-sm text-[#28231c] transition hover:border-[#113b32]"
          >
            关闭
          </button>
        </div>
      </div>
    </div>
  );
}

function IdeaFeed({
  ideas,
  loading,
  likingId,
  onLike,
  onShare,
  compact = false,
  emptyText,
}: {
  ideas: Idea[];
  loading: boolean;
  likingId: number | null;
  onLike: (id: number) => void;
  onShare: (idea: Idea) => void;
  compact?: boolean;
  emptyText: string;
}) {
  if (loading) {
    return (
      <div className="flex h-32 items-center justify-center rounded-[8px] bg-white/70 text-[#6f675c] ring-1 ring-black/6">
        <Loader2 className="mr-2 animate-spin" size={18} />
        加载中
      </div>
    );
  }

  if (ideas.length === 0) {
    return <div className="rounded-[8px] bg-white/70 px-4 py-6 text-sm text-[#6f675c] ring-1 ring-black/6">{emptyText}</div>;
  }

  return (
    <div className={compact ? 'space-y-3' : 'space-y-4'}>
      {ideas.map((idea, index) => (
        <article
          key={idea.id}
          className={
            compact
              ? 'rounded-[8px] bg-white/8 p-4 ring-1 ring-white/10'
              : 'rounded-[8px] bg-white p-5 shadow-sm ring-1 ring-black/6'
          }
        >
          <div className="flex items-start justify-between gap-4">
            <div className="min-w-0 flex-1">
              <div className={compact ? 'mb-2 flex items-center gap-2 text-xs text-white/55' : 'mb-2 flex items-center gap-2 text-xs text-[#8a8174]'}>
                {compact && <span>#{index + 1}</span>}
                <span>{formatDate(idea.created_at)}</span>
              </div>
              <p className={compact ? 'text-sm leading-6 text-white/90' : 'text-base leading-7 text-[#26221c]'}>{idea.content}</p>
            </div>
            <div className="flex shrink-0 items-center gap-2">
              <button
                type="button"
                onClick={() => onShare(idea)}
                className={
                  compact
                    ? 'inline-flex h-10 w-10 items-center justify-center rounded-[8px] bg-white/10 text-white transition hover:bg-white/16'
                    : 'inline-flex h-10 w-10 items-center justify-center rounded-[8px] border border-black/10 bg-[#fbfaf7] transition hover:border-[#113b32]'
                }
                aria-label="分享这个想法"
                title="分享这个想法"
              >
                <Share2 size={16} />
              </button>
              <button
                type="button"
                onClick={() => onLike(idea.id)}
                disabled={idea.liked || likingId === idea.id}
                className={
                  compact
                    ? 'inline-flex h-10 shrink-0 items-center gap-1 rounded-[8px] bg-white/10 px-3 text-sm text-white transition hover:bg-white/16 disabled:cursor-not-allowed disabled:text-[#d6ff6b]'
                    : 'inline-flex h-10 shrink-0 items-center gap-1 rounded-[8px] border border-black/10 bg-[#fbfaf7] px-3 text-sm transition hover:border-[#113b32] disabled:cursor-not-allowed disabled:bg-[#edf5df] disabled:text-[#476b10]'
                }
                aria-label={idea.liked ? '已支持' : '支持这个想法'}
                title={idea.liked ? '已支持' : '支持这个想法'}
              >
                {likingId === idea.id ? <Loader2 className="animate-spin" size={16} /> : <Heart size={16} fill={idea.liked ? 'currentColor' : 'none'} />}
                {idea.like_count}
              </button>
            </div>
          </div>
        </article>
      ))}
    </div>
  );
}

function sortTop(left: Idea, right: Idea) {
  if (right.like_count !== left.like_count) return right.like_count - left.like_count;
  return new Date(right.created_at).getTime() - new Date(left.created_at).getTime();
}

createRoot(document.getElementById('root')!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
