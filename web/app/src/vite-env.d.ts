/// <reference types="vite/client" />

interface ImportMetaEnv {
  readonly VITE_ANDROID_APP_URL?: string;
  readonly VITE_DESKTOP_APP_URL?: string;
  readonly VITE_PARTY_SERVER_URL?: string;
}

interface ImportMeta {
  readonly env: ImportMetaEnv;
}

declare const DEV_EXTENSION_ID: string;
