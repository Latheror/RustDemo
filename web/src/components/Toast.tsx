import { useEffect } from "react";
import { AlertCircle, CheckCircle2, Info, X } from "lucide-react";

import { useChatStore } from "../stores/chatStore";

const icons = {
  info: Info,
  success: CheckCircle2,
  error: AlertCircle,
};

export function Toast() {
  const toast = useChatStore((state) => state.toast);
  const dismiss = useChatStore((state) => state.dismissToast);

  useEffect(() => {
    if (!toast) return;
    const timer = window.setTimeout(dismiss, toast.kind === "error" ? 6000 : 3500);
    return () => window.clearTimeout(timer);
  }, [toast, dismiss]);

  if (!toast) return null;
  const Icon = icons[toast.kind];
  return (
    <div
      className={`toast toast-${toast.kind}`}
      role={toast.kind === "error" ? "alert" : "status"}
      aria-live={toast.kind === "error" ? "assertive" : "polite"}
    >
      <Icon aria-hidden="true" size={18} />
      <span>{toast.text}</span>
      <button
        aria-label="Dismiss notification"
        className="icon-button"
        onClick={dismiss}
      >
        <X aria-hidden="true" size={16} />
      </button>
    </div>
  );
}
