'use client';

import * as React from 'react';

import { cn } from '@/components/shared/utils';

/** A conversation: its messages (a Message Scroller) over the box to write the next one. */
function Chat({ className, ...props }: React.ComponentProps<'div'>) {
  return <div data-slot="chat" className={cn('flex min-h-0 flex-1 flex-col', className)} {...props} />;
}

/** The box to write the next message; Enter sends, Shift+Enter starts a new line. */
function ChatForm({ className, ...props }: React.ComponentProps<'form'>) {
  return <form data-slot="chat-form" className={cn('grid gap-2 border-t p-3', className)} {...props} />;
}

function ChatInput({ className, onKeyDown, ...props }: React.ComponentProps<'textarea'>) {
  return (
    <textarea
      data-slot="chat-input"
      rows={2}
      className={cn(
        'field-sizing-content max-h-40 min-h-16 w-full resize-none rounded-md border border-input bg-transparent px-3 py-2 text-base shadow-xs outline-none placeholder:text-muted-foreground focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 disabled:opacity-50 md:text-sm',
        className,
      )}
      onKeyDown={(event) => {
        onKeyDown?.(event);
        if (event.defaultPrevented) return;
        if (event.key === 'Enter' && !event.shiftKey && !event.nativeEvent.isComposing) {
          event.preventDefault();
          event.currentTarget.form?.requestSubmit();
        }
      }}
      {...props}
    />
  );
}

export { Chat, ChatForm, ChatInput };
