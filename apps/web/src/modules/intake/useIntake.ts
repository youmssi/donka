'use client';

import { keepPreviousData, useMutation, useQuery, useQueryClient } from '@tanstack/react-query';

import { assignRequest, getFollowUp, listCalls, listQueue, logCall, moveRequest } from './intake.service';
import type { CallOutcome, QueueFilters, RequestStatus } from './schema';

/** The queue refreshes on its own, so new requests show without reloading the page. */
export const REFRESH_MS = 15_000;

const keys = {
  queue: (projectId: string) => ['project', projectId, 'intake'] as const,
  list: (projectId: string, filters: QueueFilters, offset: number) =>
    ['project', projectId, 'intake', 'list', filters, offset] as const,
  calls: (projectId: string, id: string) => ['project', projectId, 'intake', 'calls', id] as const,
};

export function useQueue(projectId: string, filters: QueueFilters, me: string, offset: number) {
  return useQuery({
    queryKey: keys.list(projectId, filters, offset),
    queryFn: () => listQueue(projectId, filters, me, offset),
    placeholderData: keepPreviousData,
    refetchInterval: REFRESH_MS,
  });
}

export function useFollowUpState(projectId: string, id: string) {
  return useQuery({
    queryKey: [...keys.queue(projectId), 'follow-up', id] as const,
    queryFn: () => getFollowUp(projectId, id),
    enabled: id !== '',
  });
}

export function useCalls(projectId: string, id: string) {
  return useQuery({ queryKey: keys.calls(projectId, id), queryFn: () => listCalls(projectId, id) });
}

export function useFollowUp(projectId: string, id: string) {
  const client = useQueryClient();
  const refresh = () => void client.invalidateQueries({ queryKey: keys.queue(projectId) });
  return {
    assign: useMutation({
      mutationFn: (assigneeId: string | null) => assignRequest(projectId, id, assigneeId),
      onSuccess: refresh,
    }),
    move: useMutation({
      mutationFn: (status: RequestStatus) => moveRequest(projectId, id, status),
      onSuccess: refresh,
    }),
    call: useMutation({
      mutationFn: ({ outcome, nextAppointment }: { outcome: CallOutcome; nextAppointment: string | null }) =>
        logCall(projectId, id, outcome, nextAppointment),
      onSuccess: refresh,
    }),
  };
}
