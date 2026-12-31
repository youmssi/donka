'use client';

import {
  Archive,
  ArchiveRestore,
  Check,
  MessageSquarePlus,
  MessagesSquare,
  MoreHorizontal,
  PenLine,
  Trash2,
} from 'lucide-react';
import { useTranslations } from 'next-intl';
import { useState } from 'react';

import { When } from '@/components/shared/format';
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from '@/components/ui/alert-dialog';
import { Button } from '@/components/ui/button';
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';

import type { ConversationThread } from './schema';

/** The longest name the server takes for a thread. */
export const MAX_TITLE = 120;

export interface ConversationThreadsProps {
  threads: ConversationThread[] | null;
  /** Which thread is open; `null` while the list is still loading or empty. */
  current: string | null;
  /** Whether the person may rename a thread or put it aside (editors and owners). */
  editable: boolean;
  /** Whether the person may remove one for good (owners). */
  removable: boolean;
  /** Whether the threads put aside are listed too. */
  showingAside: boolean;
  onOpen: (id: string) => void;
  onStart: () => void;
  onRename: (id: string, title: string) => void;
  onAside: (id: string, aside: boolean) => void;
  onRemove: (id: string) => void;
  onShowAside: (showing: boolean) => void;
}

/**
 * The threads of one decision's conversation (DNK-126): which one is open, a menu to switch, and
 * what an editor or an owner may do with it. A thread nobody named shows its date instead, which
 * is how the conversations this feature took over read. Putting a thread aside only hides it from
 * the list; removing one is an owner's act, confirmed first, and the server refuses it while a
 * proposal the thread asked for sits in the decision.
 */
export function ConversationThreads({
  threads,
  current,
  editable,
  removable,
  showingAside,
  onOpen,
  onStart,
  onRename,
  onAside,
  onRemove,
  onShowAside,
}: ConversationThreadsProps) {
  const t = useTranslations('conversation.threads');
  const [renaming, setRenaming] = useState<ConversationThread | null>(null);
  const [name, setName] = useState('');
  const [removing, setRemoving] = useState<ConversationThread | null>(null);
  const open = threads?.find((one) => one.id === current) ?? null;

  // One row at every width: the name takes the slack and is cut, the rest keeps its size. The row
  // never wraps, so the conversation below does not lose a second row of height on a phone.
  return (
    <div className="flex items-center gap-1 border-b px-4 py-2 sm:gap-2">
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <Button variant="outline" size="sm" className="min-w-0 flex-1 justify-start" disabled={!threads}>
            <MessagesSquare aria-hidden />
            <span className="min-w-0 truncate">{open ? nameOf(open, t('untitled')) : t('label')}</span>
          </Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="start" className="max-h-80 w-72 overflow-y-auto">
          <DropdownMenuLabel>{t('label')}</DropdownMenuLabel>
          {threads?.length === 0 ? (
            <DropdownMenuItem disabled>{t('none')}</DropdownMenuItem>
          ) : (
            threads?.map((one) => (
              <DropdownMenuItem key={one.id} onSelect={() => onOpen(one.id)} className="gap-2">
                {one.id === current ? <Check aria-hidden /> : <span className="size-4" aria-hidden />}
                <span className="grid min-w-0 flex-1">
                  <span className="truncate">{nameOf(one, t('untitled'))}</span>
                  <span className="flex min-w-0 gap-1 text-xs text-muted-foreground">
                    <span className="truncate">
                      {t('messages', { count: one.messages })}
                      {one.archivedAt ? ` · ${t('aside')}` : ''}
                    </span>
                    <span aria-hidden>·</span>
                    <When value={one.lastAt ?? one.createdAt} as="ago" />
                  </span>
                </span>
              </DropdownMenuItem>
            ))
          )}
          <DropdownMenuSeparator />
          <DropdownMenuItem onSelect={() => onShowAside(!showingAside)}>
            <Archive aria-hidden />
            {showingAside ? t('hideAside') : t('showAside')}
          </DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>

      {/* Narrow screens keep the icon alone; the name stays reachable as the button's label. */}
      <Button variant="ghost" size="sm" onClick={onStart} aria-label={t('new')} className="shrink-0">
        <MessageSquarePlus aria-hidden />
        <span className="hidden sm:inline">{t('new')}</span>
      </Button>

      {/* When each thread was last worked in belongs to the list, where it tells them apart;
          beside one open thread it only competes with its name for the row. */}
      {open ? (
        <span className="hidden shrink-0 text-xs text-muted-foreground lg:inline">
          <When value={open.lastAt ?? open.createdAt} as="ago" />
        </span>
      ) : null}

      {open && editable ? (
        <DropdownMenu>
          <DropdownMenuTrigger asChild>
            <Button variant="ghost" size="sm" className="shrink-0" aria-label={t('actions')}>
              <MoreHorizontal aria-hidden />
            </Button>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end">
            <DropdownMenuItem
              onSelect={() => {
                setName(open.title ?? '');
                setRenaming(open);
              }}
            >
              <PenLine aria-hidden />
              {t('rename')}
            </DropdownMenuItem>
            <DropdownMenuItem onSelect={() => onAside(open.id, !open.archivedAt)}>
              {open.archivedAt ? <ArchiveRestore aria-hidden /> : <Archive aria-hidden />}
              {open.archivedAt ? t('restore') : t('putAside')}
            </DropdownMenuItem>
            {removable ? (
              <>
                <DropdownMenuSeparator />
                <DropdownMenuItem variant="destructive" onSelect={() => setRemoving(open)}>
                  <Trash2 aria-hidden />
                  {t('remove')}
                </DropdownMenuItem>
              </>
            ) : null}
          </DropdownMenuContent>
        </DropdownMenu>
      ) : null}

      <Dialog open={renaming !== null} onOpenChange={(shown) => !shown && setRenaming(null)}>
        <DialogContent>
          <form
            onSubmit={(event) => {
              event.preventDefault();
              const title = name.trim();
              if (title === '' || !renaming) return;
              onRename(renaming.id, title);
              setRenaming(null);
            }}
          >
            <DialogHeader>
              <DialogTitle>{t('renameTitle')}</DialogTitle>
              <DialogDescription>{t('renameHint')}</DialogDescription>
            </DialogHeader>
            <div className="grid gap-2 py-4">
              <Label htmlFor="conversation-name">{t('nameLabel')}</Label>
              <Input
                id="conversation-name"
                value={name}
                maxLength={MAX_TITLE}
                onChange={(event) => setName(event.target.value)}
                autoFocus
              />
            </div>
            <DialogFooter>
              <Button type="button" variant="outline" onClick={() => setRenaming(null)}>
                {t('cancel')}
              </Button>
              <Button type="submit" disabled={name.trim() === ''}>
                {t('save')}
              </Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>

      <AlertDialog open={removing !== null} onOpenChange={(shown) => !shown && setRemoving(null)}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>{t('removeTitle')}</AlertDialogTitle>
            <AlertDialogDescription>
              {t('removeBody', { count: removing?.messages ?? 0 })} {t('removeAside')}
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>{t('cancel')}</AlertDialogCancel>
            <AlertDialogAction
              onClick={() => {
                if (removing) onRemove(removing.id);
                setRemoving(null);
              }}
            >
              {t('remove')}
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </div>
  );
}

/** A thread's name, or the stand-in for one nobody named. */
function nameOf(thread: ConversationThread, untitled: string): string {
  return thread.title ?? untitled;
}
