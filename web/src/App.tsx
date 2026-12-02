import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { BrowserRouter, Navigate, Route, Routes } from "react-router-dom";
import { useEffect } from "react";

import { AdminPage } from "./components/admin/AdminPage";
import { ChatPage } from "./components/chat/ChatPage";
import { Toast } from "./components/Toast";
import { useTheme } from "./hooks/useTheme";
import { validateNickname } from "./lib/validation";
import { useChatStore } from "./stores/chatStore";

const queryClient = new QueryClient({
  defaultOptions: {
    queries: {
      retry: 1,
      refetchOnWindowFocus: false,
      staleTime: 3000,
    },
  },
});

function ApplicationRoutes() {
  const setNickname = useChatStore((state) => state.setNickname);
  useTheme();

  useEffect(() => {
    const saved = sessionStorage.getItem("rustchat-nickname");
    if (saved && !validateNickname(saved)) setNickname(saved);
  }, [setNickname]);

  return (
    <>
      <Routes>
        <Route path="/" element={<ChatPage />} />
        <Route path="/admin" element={<AdminPage />} />
        <Route path="*" element={<Navigate replace to="/" />} />
      </Routes>
      <Toast />
    </>
  );
}

export function App() {
  return (
    <QueryClientProvider client={queryClient}>
      <BrowserRouter>
        <ApplicationRoutes />
      </BrowserRouter>
    </QueryClientProvider>
  );
}
