import { useEffect, useRef } from "react";

export function useCtrlSave(onSave: () => void) {
  const ref = useRef(onSave);
  ref.current = onSave;
  useEffect(() => {
    function handler(e: KeyboardEvent) {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "s") {
        e.preventDefault();
        ref.current();
      }
    }
    window.addEventListener("keydown", handler);
    return () => window.removeEventListener("keydown", handler);
  }, []);
}
