import { X } from 'lucide-react';
import { useUi } from '@/state/ui';

/** Closes the panel on the right (Up Next, Lyrics). */
export function PanelClose() {
  const close = useUi((s) => s.closeSidePanel);
  return (
    <button
      type="button"
      onClick={close}
      className="grid size-7 flex-none cursor-pointer place-items-center rounded-full text-secondary transition-colors hover:bg-quinary hover:text-primary"
      aria-label="Close panel"
      title="Close panel"
    >
      <X size={15} />
    </button>
  );
}
