import * as React from 'react';
import { X } from 'lucide-react';

import { cn } from '@/components/shared/utils';

/** A list of attachments: files sent with a message, or the sources an answer cites. */
function Attachments({ className, ...props }: React.ComponentProps<'ul'>) {
  return <ul data-slot="attachments" className={cn('flex flex-wrap gap-1.5', className)} {...props} />;
}

/** One attachment: an icon, a name and an optional detail; removable while a message is written. */
function Attachment({
  className,
  icon,
  name,
  detail,
  removeLabel,
  onRemove,
  ...props
}: Omit<React.ComponentProps<'li'>, 'children'> & {
  icon?: React.ReactNode;
  name: string;
  detail?: string;
  /** The accessible name of the remove button; required with `onRemove`. */
  removeLabel?: string;
  onRemove?: () => void;
}) {
  return (
    <li
      data-slot="attachment"
      className={cn(
        'inline-flex max-w-full min-w-0 items-center gap-1.5 rounded-md border bg-background px-2 py-1 text-xs text-foreground [&>svg]:size-3.5 [&>svg]:shrink-0',
        className,
      )}
      {...props}
    >
      {icon}
      <span className="truncate font-medium">{name}</span>
      {detail ? <span className="truncate text-muted-foreground">{detail}</span> : null}
      {onRemove ? (
        <button
          type="button"
          aria-label={removeLabel}
          className="-mr-1 rounded-sm p-0.5 text-muted-foreground hover:bg-muted hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
          onClick={onRemove}
        >
          <X aria-hidden className="size-3" />
        </button>
      ) : null}
    </li>
  );
}

export { Attachment, Attachments };
