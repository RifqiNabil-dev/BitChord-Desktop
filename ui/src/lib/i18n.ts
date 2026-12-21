import { useUiContentPreferencesQuery } from '@/hooks/useMusicQueries';
import { translate, type I18nKey } from '@/lib/i18nCore';
import type { AppLanguage } from '@/lib/tauri';

export { translate, type I18nKey };

export function useI18n() {
  const { data: prefs } = useUiContentPreferencesQuery();
  const lang: AppLanguage = prefs?.appLanguage === 'id' ? 'id' : 'en';
  const t = (key: I18nKey, params?: Record<string, string | number>) => translate(lang, key, params);
  return { lang, t };
}
