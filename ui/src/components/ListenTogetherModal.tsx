import { useState } from 'react';
import { Check, ChevronDown, Copy, Loader2, LogOut, Users, X } from 'lucide-react';
import {
  useListenTogetherMutations,
  useListenTogetherRelayConfigQuery,
  useListenTogetherState,
} from '@/hooks/useMusicQueries';
import { useI18n } from '@/lib/i18n';
import { extractErrorMessage } from '@/lib/tauri';
import { usePlayerStore } from '@/stores/usePlayerStore';

const ROOM_CODE_RE = /^(?:BC-?)?[A-Z0-9]{4}$/;

function normalizeCode(input: string): string {
  return input.toUpperCase().replace(/[^A-Z0-9]/g, '');
}

/** Shared Listen Together controls used by the Settings card and the quick-access modal. */
export function ListenTogetherPanel() {
  const { t } = useI18n();
  const { data: state } = useListenTogetherState();
  const { data: relay } = useListenTogetherRelayConfigQuery();
  const { create, join, leave, updateRelay } = useListenTogetherMutations();
  const [joinCode, setJoinCode] = useState('');
  const [copied, setCopied] = useState(false);
  const [relayDraft, setRelayDraft] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const current = state ?? { status: 'disconnected' as const };
  const busy = create.isPending || join.isPending || current.status === 'connecting';
  const shownError =
    error ?? (current.status === 'disconnected' ? (current.error ?? null) : null);

  const run = async (action: () => Promise<unknown>) => {
    setError(null);
    try {
      await action();
    } catch (err) {
      setError(extractErrorMessage(err));
    }
  };

  const handleJoin = () => {
    if (!ROOM_CODE_RE.test(normalizeCode(joinCode))) {
      setError(t('ltInvalidCode'));
      return;
    }
    void run(() => join.mutateAsync(joinCode));
  };

  const handleCopy = async (code: string) => {
    try {
      await navigator.clipboard.writeText(code);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1600);
    } catch {
      /* clipboard unavailable */
    }
  };

  const pill =
    'inline-flex items-center gap-1.5 rounded-full px-4 py-1.5 text-[12.5px] font-semibold transition-colors disabled:opacity-45';

  return (
    <div className="space-y-4">
      <p className="text-[12px] text-[var(--systemSecondary)]">{t('ltDescription')}</p>

      {(current.status === 'hosting' || current.status === 'joined') && (
        <div className="space-y-3 rounded-[12px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)] p-4">
          <div className="text-[11.5px] text-[var(--systemSecondary)]">
            {current.status === 'hosting'
              ? t('ltHosting', { n: current.participants })
              : t('ltJoined', { host: current.hostName, n: current.participants })}
          </div>
          <div className="flex items-center gap-2">
            <div className="min-w-0 flex-1">
              <div className="text-[10.5px] font-semibold tracking-[0.1em] text-[var(--systemTertiary)] uppercase">
                {t('ltRoomCode')}
              </div>
              <div className="font-mono text-[26px] leading-8 font-bold tracking-[0.12em] text-[var(--systemPrimary)] select-all">
                {current.roomCode}
              </div>
            </div>
            <button
              type="button"
              onClick={() => void handleCopy(current.roomCode)}
              className={`${pill} border border-[var(--labelDivider)] text-[var(--systemPrimary)] hover:bg-[var(--systemQuaternary)]/60`}
            >
              {copied ? <Check className="h-3.5 w-3.5" /> : <Copy className="h-3.5 w-3.5" />}
              <span>{copied ? t('ltCopied') : t('ltCopy')}</span>
            </button>
          </div>
          <button
            type="button"
            onClick={() => void run(() => leave.mutateAsync())}
            disabled={leave.isPending}
            className={`${pill} bg-[var(--systemQuaternary)] text-[var(--systemPrimary)] hover:bg-[var(--systemQuaternary)]/70`}
          >
            <LogOut className="h-3.5 w-3.5" />
            <span>{current.status === 'hosting' ? t('ltStopHosting') : t('ltLeave')}</span>
          </button>
        </div>
      )}

      {(current.status === 'disconnected' || current.status === 'connecting') && (
        <div className="space-y-3">
          <button
            type="button"
            disabled={busy}
            onClick={() => void run(() => create.mutateAsync())}
            className={`${pill} bg-[var(--keyColorBG)] text-white hover:brightness-110`}
          >
            {create.isPending || current.status === 'connecting' ? (
              <Loader2 className="h-3.5 w-3.5 animate-spin" />
            ) : (
              <Users className="h-3.5 w-3.5" />
            )}
            <span>{current.status === 'connecting' ? t('ltConnecting') : t('ltCreateRoom')}</span>
          </button>

          <div className="flex items-center gap-2">
            <input
              value={joinCode}
              onChange={(e) => setJoinCode(e.target.value.toUpperCase().slice(0, 7))}
              onKeyDown={(e) => {
                if (e.key === 'Enter') handleJoin();
              }}
              placeholder={t('ltJoinPlaceholder')}
              aria-label={t('ltJoinRoom')}
              spellCheck={false}
              autoComplete="off"
              className="h-9 w-36 rounded-[10px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)] px-3 font-mono text-[14px] tracking-[0.12em] text-[var(--systemPrimary)] outline-none placeholder:text-[var(--systemTertiary)] focus:border-[var(--keyColor)]"
            />
            <button
              type="button"
              disabled={busy || joinCode.trim().length === 0}
              onClick={handleJoin}
              className={`${pill} border border-[var(--labelDivider)] text-[var(--systemPrimary)] hover:bg-[var(--systemQuaternary)]/60`}
            >
              {join.isPending && <Loader2 className="h-3.5 w-3.5 animate-spin" />}
              <span>{t('ltJoin')}</span>
            </button>
          </div>
        </div>
      )}

      {shownError && (
        <p role="alert" className="text-[12px] text-[var(--systemRed,#ff453a)]">
          {shownError}
        </p>
      )}

      <details className="group rounded-[10px] border border-[var(--labelDivider)] px-3 py-2">
        <summary className="flex cursor-pointer list-none items-center justify-between text-[12px] font-semibold text-[var(--systemSecondary)]">
          <span>{t('ltAdvanced')}</span>
          <ChevronDown className="h-3.5 w-3.5 transition-transform group-open:rotate-180" />
        </summary>
        <div className="mt-3 space-y-2">
          <label className="block text-[11.5px] font-semibold text-[var(--systemPrimary)]">
            {t('ltCustomRelay')}
            <input
              value={relayDraft ?? relay?.customUrl ?? ''}
              onChange={(e) => setRelayDraft(e.target.value)}
              placeholder="wss://listen.example.com/ws"
              spellCheck={false}
              className="mt-1 h-9 w-full rounded-[10px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)] px-3 text-[12.5px] font-normal text-[var(--systemPrimary)] outline-none placeholder:text-[var(--systemTertiary)] focus:border-[var(--keyColor)]"
            />
          </label>
          <p className="text-[11px] text-[var(--systemTertiary)]">
            {t('ltCustomRelayHint')}
            {relay ? ` ${t('ltEffectiveRelay')}: ${relay.effectiveUrl}` : ''}
          </p>
          <button
            type="button"
            disabled={updateRelay.isPending || relayDraft === null}
            onClick={() =>
              void run(async () => {
                await updateRelay.mutateAsync(relayDraft?.trim() ? relayDraft.trim() : null);
                setRelayDraft(null);
              })
            }
            className={`${pill} border border-[var(--labelDivider)] text-[var(--systemPrimary)] hover:bg-[var(--systemQuaternary)]/60`}
          >
            <span>{t('ltSave')}</span>
          </button>
        </div>
      </details>
    </div>
  );
}

/** Quick-access drawer opened from the player bar. */
export function ListenTogetherModal() {
  const { t } = useI18n();
  const open = usePlayerStore((s) => s.listenTogetherModalOpen);
  const setOpen = usePlayerStore((s) => s.setListenTogetherModalOpen);
  if (!open) return null;
  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-[var(--modalScrimColor)] p-4 backdrop-blur-md"
      onClick={() => setOpen(false)}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-label={t('sectionListenTogether')}
        onClick={(e) => e.stopPropagation()}
        className="liquid-glass relative flex max-h-[85vh] w-full max-w-[440px] flex-col overflow-hidden rounded-[20px] border border-white/15 text-[var(--systemPrimary)] shadow-[0_24px_80px_rgba(0,0,0,0.55)]"
      >
        <div className="flex items-center justify-between border-b border-[var(--labelDivider)] px-5 py-3.5">
          <div className="flex items-center gap-2.5">
            <Users className="h-4.5 w-4.5 text-[var(--keyColor)]" />
            <h2 className="text-[16px] font-bold tracking-[-0.01em]">{t('sectionListenTogether')}</h2>
          </div>
          <button
            type="button"
            onClick={() => setOpen(false)}
            aria-label={t('commonClose')}
            className="grid size-8 place-items-center rounded-full text-[var(--systemSecondary)] hover:bg-[var(--systemQuaternary)]/60"
          >
            <X className="h-4 w-4" />
          </button>
        </div>
        <div className="overflow-y-auto px-5 py-4">
          <ListenTogetherPanel />
        </div>
      </div>
    </div>
  );
}