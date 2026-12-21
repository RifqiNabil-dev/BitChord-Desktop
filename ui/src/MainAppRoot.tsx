import { QueryClientProvider } from '@tanstack/react-query';
import { App } from '@/App';
import { createAppQueryClient } from '@/lib/queryClient';

const queryClient = createAppQueryClient();

export function MainAppRoot() {
  return (
    <QueryClientProvider client={queryClient}>
      <App />
    </QueryClientProvider>
  );
}
