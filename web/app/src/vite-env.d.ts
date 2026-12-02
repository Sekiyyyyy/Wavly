/// <reference types="vite/client" />

interface ImportMetaEnv {
  readonly VITE_WINDOWS_SETUP_URL?: string;
  readonly VITE_WINDOWS_PORTABLE_URL?: string;
  readonly VITE_ANDROID_APK_URL?: string;
  readonly VITE_WINDOWS_VERSION?: string;
  readonly VITE_ANDROID_VERSION?: string;
  readonly VITE_PARTY_SERVER_URL?: string;
}

interface ImportMeta {
  readonly env: ImportMetaEnv;
}

declare const DEV_EXTENSION_ID: string;
