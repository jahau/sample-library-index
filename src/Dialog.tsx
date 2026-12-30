import { type ReactNode, useEffect, useId, useRef } from "react";

export function Dialog({
  title,
  action,
  danger = false,
  onAction,
  onClose,
  children,
}: {
  title: string;
  action: string;
  danger?: boolean;
  onAction: () => void;
  onClose: () => void;
  children: ReactNode;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  const id = useId();
  useEffect(() => {
    const dialog = ref.current;
    if (dialog && !dialog.open) dialog.showModal();
  }, []);
  return (
    <dialog ref={ref} aria-labelledby={id} onClose={onClose}>
      <h2 id={id}>{title}</h2>
      {children}
      <div className="actions">
        <button type="button" onClick={onClose}>
          Cancel
        </button>
        <button type="button" className={danger ? "danger" : "primary"} onClick={onAction}>
          {action}
        </button>
      </div>
    </dialog>
  );
}
