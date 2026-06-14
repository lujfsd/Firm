export type ShareableIdea = {
  id: number;
  content: string;
};

export const SHARE_TEXT_LIMIT = 80;
export const SHARE_TITLE = 'Firm - 有个想法想请你评一评';

type ShareNavigator = Navigator & {
  share?: (data: ShareData) => Promise<void>;
};

export type ShareResult =
  | { status: 'shared'; message: string; url: string }
  | { status: 'copied'; message: string; url: string }
  | { status: 'manual'; message: string; url: string }
  | { status: 'cancelled'; url: string };

export function shareUrl(idea: ShareableIdea, origin = window.location.origin): string {
  return `${origin}/ideas/${idea.id}`;
}

export function shareText(content: string): string {
  const trimmed = content.trim();
  if (trimmed.length <= SHARE_TEXT_LIMIT) return trimmed;
  return `${trimmed.slice(0, SHARE_TEXT_LIMIT)}...`;
}

export function isWechatBrowser(userAgent = navigator.userAgent): boolean {
  return /MicroMessenger/i.test(userAgent);
}

export async function copyText(text: string): Promise<'copied' | 'manual'> {
  if (navigator.clipboard?.writeText) {
    try {
      await navigator.clipboard.writeText(text);
      return 'copied';
    } catch {
      // Mobile browsers can deny async clipboard writes even from a tap.
    }
  }

  try {
    const textarea = document.createElement('textarea');
    textarea.value = text;
    textarea.setAttribute('readonly', '');
    textarea.style.position = 'fixed';
    textarea.style.left = '-9999px';
    textarea.style.opacity = '0';
    document.body.appendChild(textarea);
    textarea.select();
    const copied = document.execCommand('copy');
    textarea.remove();
    return copied ? 'copied' : 'manual';
  } catch {
    return 'manual';
  }
}

export async function shareIdea(idea: ShareableIdea, origin = window.location.origin): Promise<ShareResult> {
  const url = shareUrl(idea, origin);
  const text = shareText(idea.content);

  if (isWechatBrowser()) {
    const copied = await copyText(url);
    if (copied === 'copied') {
      return { status: 'copied', url, message: '链接已复制；微信内可点右上角菜单分享到好友或朋友圈。' };
    }
    return { status: 'manual', url, message: '复制受限；微信内可点右上角菜单分享，或手动复制链接。' };
  }

  const share = (navigator as ShareNavigator).share;
  if (typeof share === 'function') {
    try {
      await share.call(navigator, { title: SHARE_TITLE, text, url });
      return { status: 'shared', url, message: '已打开系统分享面板。' };
    } catch (err) {
      if (err instanceof DOMException && err.name === 'AbortError') return { status: 'cancelled', url };
    }
  }

  const copied = await copyText(url);
  if (copied === 'copied') {
    return { status: 'copied', url, message: '链接已复制，可以粘贴到微信聊天或朋友圈。' };
  }
  return { status: 'manual', url, message: '复制受限，请手动复制链接。' };
}
