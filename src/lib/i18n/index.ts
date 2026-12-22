import { zhCN, type Dictionary } from './zh-CN';
import { enUS } from './en-US';
import { jaJP } from './ja-JP';

export function getDict(locale: string): Dictionary {
  if (locale.startsWith('en')) return enUS;
  if (locale.startsWith('ja')) return jaJP;
  return zhCN;
}

export type { Dictionary };
