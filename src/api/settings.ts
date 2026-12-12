import { invoke } from "@tauri-apps/api/core";

export type ThemePreset = "default" | "ink" | "material" | "blueprint";
export type ThemeMode = "system" | "light" | "dark";
export type WritingFont = "system" | "serif" | "mono" | "maple" | "kai" | "georgia" | "jetbrains" | { imported: string };
export type HeadingScale = [number, number, number, number, number, number];

export interface EditingPreferences {
  font: WritingFont;
  wrapCode: boolean;
  foldHeadings: boolean;
  toolbar: boolean;
  previewTabs: boolean;
  headingScale: HeadingScale | null;
  ruledPaper: boolean;
  typewriter: boolean;
}

export interface AppearancePreferences {
  language: import("../i18n").Language;
  baseSize: number | null;
  mode: ThemeMode;
  accent: string | null;
  themePreset: ThemePreset;
  themeFile: string | null;
  editing: EditingPreferences;
}

export interface Stylesheet {
  name: string;
  css: string;
}

export interface WorkspaceLayout {
  sidebar: number | null;
  inspector: number | null;
}

export interface Appearance extends AppearancePreferences {
  systemSize: number;
  stylesheet: Stylesheet | null;
  themeCss: string | null;
  workspace: WorkspaceLayout;
}

export type GlobalAction = "quick" | "standalone" | "focusNote" | "search" | "dock" | "openWorkspace";
export type LocalBindings = Record<string, string | null>;
export type NotePreferences = { dockEdge: "left" | "right"; close: "dismiss" | "collapse" };
export type GlobalBindings = Record<GlobalAction, string | null> & { notes?: NotePreferences; hideDockWhenClosed?: boolean; local?: LocalBindings };

export type ImageMode = "relative" | "fixed" | "http";
export interface ImageRule { path: string; mode: ImageMode; subfolder: string; directory: string; uploadProfile?: string | null }
export type ImageUploadMethod = "multipart" | "put";
export interface ImageUpload {
  name: string;
  method: ImageUploadMethod;
  endpoint: string;
  field: string;
  responsePointer: string;
  bearer: boolean;
  publicUrl: string;
}
export interface ImageUploadProfile extends ImageUpload { id: string }
export interface ImageConfig {
  defaultMode: ImageMode;
  rules: ImageRule[];
  subfolder: string;
  directory: string;
  localDirectoryAbsolute?: boolean;
  groupByDocument: boolean;
  compress: boolean;
  uploads: ImageUploadProfile[];
  defaultUpload: string | null;
}
interface ImageFolder {
  path: string;
  effectiveRule: ImageRule | null;
  inheritedRule: ImageRule | null;
}
interface ImageSettings {
  config: ImageConfig;
  revision: number;
  folder: ImageFolder | null;
}

export const imageSettings = {
  read: (folder?: string) => invoke<ImageSettings>("read_image_settings", { folder }),
  save: (config: ImageConfig, revision: number) => invoke<ImageSettings>("save_image_settings", { config, revision }),
  saveFolder: (folder: string, rule: ImageRule | null, revision: number) =>
    invoke<ImageSettings>("save_image_folder", { folder, rule, revision }),
  preview: (folder: string, rule: ImageRule | null, id?: number) =>
    invoke<{ location: string | null; link: string | null }>("preview_image_route", { folder, rule, id }),
  saveUpload: (id: string | null, profile: ImageUpload | null, revision: number) =>
    invoke<ImageSettings>("save_image_upload_profile", { id, profile, revision }),
  key: (address: string, method: ImageUploadMethod, action: "check" | "set" | "remove") =>
    invoke<boolean>("image_key", { address, method, action }),
};

export type Section = "appearance" | "editor" | "images" | "filing" | "shortcuts" | "windows" | "startup" | "updates";
export type SettingsTarget = Section | "imageUpload";

export interface SettingsView {
  preferences: GlobalBindings;
  defaults: GlobalBindings;
  trusted: boolean;
  shortcutError: string | null;
  windows: { webviews: number; main: boolean; settings: boolean; quick: boolean };
}

export type FilingProtocol = "openAiChat" | "jevSystemOne";
export type FilingMode = "online" | "local";
export type FilingConnection = { endpoint: string; model: string; customInstructions: string };
export type FilingState = { enabled: boolean; mode: FilingMode; protocol: FilingProtocol; profiles: Record<FilingProtocol, FilingConnection> };
type ModelVersion = { version: string; bytes: number };
export type FilingModelStatus = {
  releaseConfigured: boolean;
  installed: ModelVersion | null;
  available: ModelVersion | null;
  activity: { kind: "idle" | "checking" } | { kind: "downloading"; percent: number };
};

export const readFilingModel = () =>
  invoke<FilingModelStatus>("read_filing_model");

export const checkFilingModel = (install: boolean) =>
  invoke<void>("check_filing_model", { install });

export const cancelFilingModel = () =>
  invoke<void>("cancel_filing_model");

export const removeFilingModel = () =>
  invoke<void>("remove_filing_model");

export type Status = { kind: "idle" | "manual" | "checking" | "current" | "downloading" | "ready" }
  | { kind: "available"; version: string }
  | { kind: "failed"; message: string };

export const accessibilityTrusted = () =>
  invoke<boolean>("accessibility_trusted");

export const cancelFiling = (args: { id: number; version: number; ticket: number }) =>
  invoke<void>("cancel_filing", args);

export const checkUpdate = () =>
  invoke<void>("check_update");

export const chooseThemeCss = () =>
  invoke<Stylesheet | null>("choose_theme_css");

export const confirmFiling = (args: { id: number; version: number; ticket: number }) =>
  invoke<string>("confirm_filing", args);

export const deleteTheme = (args: { file: string }) =>
  invoke<void>("delete_theme", args);

export const filingKey = (args: { protocol: FilingProtocol; action: "check" | "set" | "remove" }) =>
  invoke<boolean>("filing_key", args);

export const finishAccessibilityRequest = () =>
  invoke<void>("finish_accessibility_request");

export const installTheme = (args: { stylesheet: Stylesheet; title?: string | null; replace?: string | null }) =>
  invoke<string | null>("install_theme", args);

export const installUpdate = () =>
  invoke<void>("install_update");

export const listThemeFiles = () =>
  invoke<string[]>("list_theme_files");

export const paletteTheme = (args: { dark: boolean }) =>
  invoke<void>("palette_theme", args);

export const readAppearance = () =>
  invoke<Appearance>("read_appearance");

export const readFiling = () =>
  invoke<FilingState & { configurationUnreadable: boolean }>("read_filing");

export const readSettings = () =>
  invoke<SettingsView>("read_settings");

export const readUpdate = () =>
  invoke<Status>("read_update");

export const recordShortcut = (args: { session: number | null }) =>
  invoke<boolean>("record_shortcut", args);

export const renameTheme = (args: { file: string; title: string }) =>
  invoke<void>("rename_theme", args);

export const requestAccessibility = () =>
  invoke<boolean>("request_accessibility");

export const runningAppPath = () =>
  invoke<string>("running_app_path");

export const saveAppearance = (args: { preferences: AppearancePreferences }) =>
  invoke<void>("save_appearance", args);

export const saveFiling = (config: FilingState) =>
  invoke<FilingState>("save_filing", { config });

export const saveSettings = (args: { preferences: GlobalBindings }) =>
  invoke<void>("save_settings", args);

export const setStylesheet = (args: { stylesheet?: Stylesheet | null } = {}) =>
  invoke<void>("set_stylesheet", args);

export const showSettings = (args: { section?: SettingsTarget | null } = {}) =>
  invoke<void>("show_settings", args);

export const testFilingConnection = (args: { endpoint: string; protocol: FilingState["protocol"]; model: string }) =>
  invoke<void>("test_filing_connection", args);

export const loginStart = (enabled: boolean | null = null) => invoke<boolean>("login_start", { enabled });
export type TrayStatus = "available" | "missing" | "hidden" | "crowded";
export const systemTray = (restore = false) => invoke<TrayStatus>("system_tray", { restore });

export interface FileAssociation {
  extensions: string[];
  current: string | null;
  isDefault: boolean;
  available: boolean;
}

export const fileAssociations = (change: string | null = null) =>
  invoke<FileAssociation[]>("file_associations", { change });
