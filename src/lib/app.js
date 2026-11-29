import { invoke } from "@tauri-apps/api/core";

// Quello che la finestra chiede al lato nativo, fuori da dettatura e cronologia.

export function getPermissions() {
  return invoke("get_permissions");
}

export function openPrivacySettings(pane) {
  return invoke("open_privacy_settings", { pane });
}

export function requestAccessibility() {
  return invoke("request_accessibility_permission");
}

export function requestInputMonitoring() {
  return invoke("request_input_monitoring_permission");
}

export function retryGesture() {
  return invoke("retry_gesture");
}

/// Il nome del microfono che il sistema sta usando adesso, o null.
export function currentMicrophone() {
  return invoke("current_microphone");
}
