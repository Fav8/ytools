import { isPermissionGranted, requestPermission, sendNotification } from "@tauri-apps/plugin-notification";

/**
 * Shows a system notification, but only when the user is not looking at ytools (minimized or
 * in another window): otherwise the result is already on screen.
 */
export async function notify(title: string, body: string): Promise<void> {
  if (!document.hidden && document.hasFocus()) return;
  try {
    let granted = await isPermissionGranted();
    if (!granted) granted = (await requestPermission()) === "granted";
    if (granted) sendNotification({ title, body });
  } catch {
    // Notifications are a nicety: never fail the job because of them.
  }
}
