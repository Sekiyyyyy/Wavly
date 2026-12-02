import type { IncomingMessage, ServerResponse } from 'node:http';
import type { Plugin } from 'vite';

export function handleWavlyProxy(
  req: IncomingMessage,
  res: ServerResponse,
  next: () => void,
): Promise<void>;

export function wavlyDirectProxyPlugin(): Plugin;
