import type { ReactNode } from 'react';

/** The page title row (report §1, `.header-nav`), with what the page can do at its end. */
export function PageHeader({ title, children }: { title: string; children?: ReactNode }) {
  return (
    <div className="mx-(--body-gutter) flex items-center justify-between gap-4 pt-8">
      <h1 className="min-w-0 type-header-emphasized">{title}</h1>
      {children && <div className="flex flex-none items-center gap-1">{children}</div>}
    </div>
  );
}
