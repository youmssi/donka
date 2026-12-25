'use client';

import { keepPreviousData, useMutation, useQuery, useQueryClient } from '@tanstack/react-query';

import {
  addRule,
  assignRequest,
  confirmOverride,
  getFollowUp,
  listCalls,
  listQueue,
  listRules,
  listVerificationSettings,
  logCall,
  lookUpCustomer,
  moveRequest,
  overrideRequest,
  preAssessmentSheet,
  recordDocuments,
  removeRule,
  saveVerificationSettings,
  verifyRequest,
} from './intake.service';
import type {
  AssignmentRuleChange,
  CallOutcome,
  DocumentCheck,
  QueueFilters,
  RequestOutcome,
  RequestStatus,
  VerificationSettingsChange,
} from './schema';

/** The queue refreshes on its own, so new requests show without reloading the page. */
export const REFRESH_MS = 15_000;

const keys = {
  queue: (projectId: string) => ['project', projectId, 'intake'] as const,
  list: (projectId: string, filters: QueueFilters, offset: number) =>
    ['project', projectId, 'intake', 'list', filters, offset] as const,
  calls: (projectId: string, id: string) => ['project', projectId, 'intake', 'calls', id] as const,
  /** The request as the decision log's request page holds it, verification included. */
  request: (projectId: string, id: string) => ['project', projectId, 'requests', id] as const,
  settings: (projectId: string) => ['project', projectId, 'verification-settings'] as const,
  rules: (projectId: string) => ['project', projectId, 'assignment-rules'] as const,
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

export function useVerificationSettings(projectId: string) {
  return useQuery({ queryKey: keys.settings(projectId), queryFn: () => listVerificationSettings(projectId) });
}

export function useSaveVerificationSettings(projectId: string) {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (change: VerificationSettingsChange) => saveVerificationSettings(projectId, change),
    onSuccess: () => void client.invalidateQueries({ queryKey: keys.settings(projectId) }),
  });
}

/** What an officer does to verify a request (DNK-82); each step refreshes the request and the queue. */
export function useVerification(projectId: string, id: string) {
  const client = useQueryClient();
  const refresh = () => {
    void client.invalidateQueries({ queryKey: keys.request(projectId, id) });
    void client.invalidateQueries({ queryKey: keys.queue(projectId) });
  };
  return {
    lookup: useMutation({ mutationFn: (customerNumber: string) => lookUpCustomer(projectId, id, customerNumber) }),
    documents: useMutation({
      mutationFn: (documents: DocumentCheck[]) => recordDocuments(projectId, id, documents),
      onSuccess: refresh,
    }),
    verify: useMutation({
      mutationFn: (verified: unknown) => verifyRequest(projectId, id, verified),
      onSuccess: refresh,
    }),
    override: useMutation({
      mutationFn: ({ outcome, reason }: { outcome: RequestOutcome; reason: string }) =>
        overrideRequest(projectId, id, outcome, reason),
      onSuccess: refresh,
    }),
    confirm: useMutation({ mutationFn: () => confirmOverride(projectId, id), onSuccess: refresh }),
    sheet: useMutation({ mutationFn: (language: 'en' | 'fr') => preAssessmentSheet(projectId, id, language) }),
  };
}

export function useAssignmentRules(projectId: string) {
  return useQuery({ queryKey: keys.rules(projectId), queryFn: () => listRules(projectId) });
}

/** Adding and removing who new requests go to (owners); both refresh the list. */
export function useAssignmentRuleChanges(projectId: string) {
  const client = useQueryClient();
  const refresh = () => void client.invalidateQueries({ queryKey: keys.rules(projectId) });
  return {
    add: useMutation({
      mutationFn: (rule: AssignmentRuleChange) => addRule(projectId, rule),
      onSuccess: refresh,
    }),
    remove: useMutation({ mutationFn: (id: string) => removeRule(projectId, id), onSuccess: refresh }),
  };
}
