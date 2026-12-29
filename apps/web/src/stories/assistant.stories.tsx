import type { Meta, StoryObj } from '@storybook/nextjs-vite';
import { BookOpen, Brain, CircleAlert, PenLine, ShieldCheck } from 'lucide-react';

import { Message, MessageContent, MessageMeta } from '@/components/ui/message';
import {
  Trace,
  TraceCollapsible,
  TraceCollapsibleContent,
  TraceCollapsibleTrigger,
  TraceDescription,
  TraceIcon,
  TraceLine,
  TraceTitle,
} from '@/components/ui/trace';

import { useStoryMessages } from './fixtures';

const THINKING = 'Section 4 of the policy gives the ages. The decision checks the age against 21 and 65.';

/** The steps the assistant shows while it answers, as the conversation panel draws them. */
function AssistantPreview({ kind }: { kind: 'reading' | 'thinking' | 'writing' | 'checking' | 'failed' }) {
  const m = useStoryMessages();
  const c = m.conversation;
  const seconds = (count: number) => c.seconds.replace('{count}', String(count));
  const after = (step: typeof kind) =>
    ['reading', 'thinking', 'writing', 'checking'].indexOf(kind) >
    ['reading', 'thinking', 'writing', 'checking'].indexOf(step);
  return (
    <div className="grid max-w-xl">
      <Message from="assistant">
        <MessageContent className="w-full">
          <MessageMeta>{c.assistant}</MessageMeta>
          <Trace aria-label={c.steps}>
            <TraceLine status={kind === 'reading' ? 'running' : undefined}>
              <TraceIcon>
                <BookOpen />
              </TraceIcon>
              <TraceTitle>{kind === 'reading' ? c.reading : c.read}</TraceTitle>
              <TraceDescription>{seconds(2)}</TraceDescription>
            </TraceLine>
            {kind !== 'reading' ? (
              <TraceCollapsible defaultOpen={kind === 'thinking'}>
                <TraceCollapsibleTrigger>
                  <TraceLine status={kind === 'thinking' ? 'running' : undefined}>
                    <TraceIcon>
                      <Brain />
                    </TraceIcon>
                    <TraceTitle>{kind === 'thinking' ? c.thinkingNow : c.thought}</TraceTitle>
                    <TraceDescription>{seconds(48)}</TraceDescription>
                  </TraceLine>
                </TraceCollapsibleTrigger>
                <TraceCollapsibleContent className="text-xs whitespace-pre-wrap">{THINKING}</TraceCollapsibleContent>
              </TraceCollapsible>
            ) : null}
            {after('thinking') ? (
              <TraceLine status={kind === 'writing' ? 'running' : kind === 'failed' ? 'error' : undefined}>
                <TraceIcon>{kind === 'failed' ? <CircleAlert /> : <PenLine />}</TraceIcon>
                <TraceTitle>{kind === 'writing' ? c.writing : c.wrote}</TraceTitle>
                <TraceDescription>{seconds(6)}</TraceDescription>
              </TraceLine>
            ) : null}
            {kind === 'checking' ? (
              <TraceLine status="running">
                <TraceIcon>
                  <ShieldCheck />
                </TraceIcon>
                <TraceTitle>{c.checking}</TraceTitle>
              </TraceLine>
            ) : null}
          </Trace>
          {after('thinking') ? <p className="whitespace-pre-wrap">{c.placeholder}</p> : null}
        </MessageContent>
      </Message>
    </div>
  );
}

const meta = { title: 'UI/Assistant', component: AssistantPreview, args: { kind: 'thinking' } } satisfies Meta<
  typeof AssistantPreview
>;
export default meta;
type Story = StoryObj<typeof meta>;
export const Reading: Story = { args: { kind: 'reading' } };
export const Thinking: Story = {};
export const Writing: Story = { args: { kind: 'writing' } };
export const Checking: Story = { args: { kind: 'checking' } };
export const Failed: Story = { args: { kind: 'failed' } };
