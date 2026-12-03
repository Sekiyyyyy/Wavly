import { QueryClient } from '@tanstack/react-query';

/** The app's one query client; bounded gcTime keeps idle browsing RAM lean. */
export const queryClient = new QueryClient({
  defaultOptions: {
    queries: {
      staleTime: 5 * 60_000,
      gcTime: 4 * 60_000,
      retry: 2,
      refetchOnWindowFocus: false,
    },
  },
});
