import { ref } from 'vue'
import { format, messages, type Locale, type MessageKey } from './messages'

export const locale = ref<Locale>('en')

export function t(key: MessageKey, values?: Record<string, string | number>): string {
  return format(messages[locale.value][key], values)
}
