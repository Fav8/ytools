import { useCallback, useEffect, useRef, useState } from "react";
import { api, toAppError, type AppError } from "@/lib/api";

export interface AppUpdateState {
  /** Version that can be installed, if any. */
  available: string | null;
  checking: boolean;
  /** The last check asked by the user found nothing new. */
  upToDate: boolean;
  installing: boolean;
  /** Download progress, null while unknown. */
  percent: number | null;
  error: AppError | null;
}

const IDLE: AppUpdateState = {
  available: null,
  checking: false,
  upToDate: false,
  installing: false,
  percent: null,
  error: null,
};

/** Looks for a new ytools at startup; the user decides when to install it. */
export function useAppUpdate() {
  const [state, setState] = useState<AppUpdateState>(IDLE);
  const busy = useRef(false);

  useEffect(() => {
    let disposed = false;
    api.checkAppUpdate().then(
      (u) => !disposed && u && setState((s) => ({ ...s, available: u.version })),
      // Offline at startup is normal: only a check asked by the user reports errors.
      () => {},
    );
    return () => {
      disposed = true;
    };
  }, []);

  const check = useCallback(async () => {
    if (busy.current) return;
    busy.current = true;
    setState((s) => ({ ...s, checking: true, upToDate: false, error: null }));
    try {
      const u = await api.checkAppUpdate();
      setState({ ...IDLE, available: u?.version ?? null, upToDate: !u });
    } catch (e) {
      setState((s) => ({ ...s, checking: false, error: toAppError(e) }));
    } finally {
      busy.current = false;
    }
  }, []);

  const install = useCallback(async () => {
    if (busy.current) return;
    busy.current = true;
    setState((s) => ({ ...s, installing: true, percent: null, error: null }));
    try {
      // On success ytools restarts while this is pending.
      await api.installAppUpdate(({ downloaded, total }) =>
        setState((s) => ({ ...s, percent: total ? Math.min(100, (downloaded * 100) / total) : null })),
      );
    } catch (e) {
      setState((s) => ({ ...s, installing: false, percent: null, error: toAppError(e) }));
    } finally {
      busy.current = false;
    }
  }, []);

  return { state, check, install };
}

export type AppUpdater = ReturnType<typeof useAppUpdate>;
