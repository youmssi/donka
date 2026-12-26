import * as React from 'react';
import { cva, type VariantProps } from 'class-variance-authority';

import { cn } from '@/components/shared/utils';

const messageVariants = cva('group/message flex w-full gap-2', {
  variants: {
    from: {
      user: 'justify-end',
      assistant: 'justify-start',
    },
  },
  defaultVariants: { from: 'assistant' },
});

/** One message of a conversation; `from` aligns it and colours its content. */
function Message({ className, from, ...props }: React.ComponentProps<'div'> & VariantProps<typeof messageVariants>) {
  return (
    <div
      data-slot="message"
      data-from={from ?? 'assistant'}
      className={cn(messageVariants({ from }), className)}
      {...props}
    />
  );
}

function MessageContent({ className, ...props }: React.ComponentProps<'div'>) {
  return (
    <div
      data-slot="message-content"
      className={cn(
        'grid max-w-[85%] min-w-0 gap-2 rounded-lg px-3 py-2 text-sm break-words',
        'group-data-[from=assistant]/message:bg-muted group-data-[from=user]/message:bg-primary group-data-[from=user]/message:text-primary-foreground',
        className,
      )}
      {...props}
    />
  );
}

/** Who wrote it and when, in small print under or over the content. */
function MessageMeta({ className, ...props }: React.ComponentProps<'p'>) {
  return (
    <p
      data-slot="message-meta"
      className={cn('text-xs opacity-80 group-data-[from=assistant]/message:text-muted-foreground', className)}
      {...props}
    />
  );
}

export { Message, MessageContent, MessageMeta, messageVariants };
