// Flujo del asistente de importación, sin Svelte ni Tauri, para poder probarlo con `node --test`.
//
// Reglas:
// - El plan lo calcula y lo guarda Rust; aquí solo se guarda su vista y el token.
// - Cambiar origen, destino o selección anula el plan mostrado (y su token).
// - «Importar» solo se envía una vez: mientras se aplica, nada más se puede pulsar.
// - El éxito solo se muestra cuando Rust confirma el guardado.
// - Un plan caducado nunca se vuelve a enviar solo: se vuelve a «Revisión» para revisarlo.
import type {
  ApplyResultView,
  DestView,
  LegacyPreviewView,
  LibraryChoice,
  PlanView,
  WizardError,
  WizardErrorCode,
} from "./types";

export interface ImportApi {
  reset(): Promise<void>;
  cancel(): Promise<void>;
  chooseSource(): Promise<LegacyPreviewView | null>;
  chooseDest(): Promise<DestView | null>;
  prepare(profileIds: string[], settings: boolean): Promise<PlanView>;
  apply(token: string): Promise<ApplyResultView>;
  openInPlay(): Promise<LibraryChoice | null>;
}

export type Step = "origin" | "profiles" | "review" | "confirm" | "result";
export const steps: { id: Exclude<Step, "result">; label: string }[] = [
  { id: "origin", label: "Origen" },
  { id: "profiles", label: "Perfiles" },
  { id: "review", label: "Revisión" },
  { id: "confirm", label: "Confirmar" },
];

export type Busy = null | "source" | "dest" | "prepare" | "apply" | "open";

export interface FlowState {
  step: Step;
  source: LegacyPreviewView | null;
  sourceError: WizardError | null;
  dest: DestView | null;
  destError: WizardError | null;
  /** IDs marcados, en el orden del origen. */
  selected: string[];
  settings: boolean;
  plan: PlanView | null;
  planError: WizardError | null;
  result: ApplyResultView | null;
  applyError: WizardError | null;
  busy: Busy;
}

export function initialState(): FlowState {
  return {
    step: "origin",
    source: null,
    sourceError: null,
    dest: null,
    destError: null,
    selected: [],
    settings: false,
    plan: null,
    planError: null,
    result: null,
    applyError: null,
    busy: null,
  };
}

export function toWizardError(e: unknown): WizardError {
  if (e && typeof e === "object" && "code" in e && "message" in e) {
    const w = e as Partial<WizardError> & { code: WizardErrorCode; message: string };
    return { ...w, checkedState: w.checkedState ?? null, recovery: w.recovery ?? [] };
  }
  return { code: "io", message: String(e), checkedState: null, recovery: [] };
}

/** Se puede cerrar o cancelar mientras no se esté guardando. */
export function canCancel(s: FlowState): boolean {
  return s.busy !== "apply";
}

/** «Siguiente» está disponible. Función pura para que la interfaz la derive del estado. */
export function canNext(s: FlowState): boolean {
  if (s.busy) return false;
  switch (s.step) {
    case "origin":
      return s.source !== null && s.dest !== null;
    case "profiles":
      return s.selected.length > 0 || (s.settings && s.source?.settings != null);
    case "review":
      return s.plan !== null && s.plan.hasChanges;
    default:
      return false;
  }
}

/** Errores que piden revisar el plan otra vez (nunca se reenvía solo). */
const needsReview: WizardErrorCode[] = ["plan_stale", "plan_expired"];

export class ImportFlow {
  state: FlowState = initialState();
  private api: ImportApi;
  private onChange: (s: FlowState) => void;

  constructor(api: ImportApi, onChange: (s: FlowState) => void = () => {}) {
    this.api = api;
    this.onChange = onChange;
  }

  private set(patch: Partial<FlowState>) {
    this.state = { ...this.state, ...patch };
    this.onChange(this.state);
  }

  /** Cualquier cambio de origen, destino o selección anula el plan mostrado. */
  private invalidate(): Partial<FlowState> {
    return { plan: null, planError: null };
  }

  get applying(): boolean {
    return this.state.busy === "apply";
  }

  get canCancel(): boolean {
    return canCancel(this.state);
  }

  get canNext(): boolean {
    return canNext(this.state);
  }

  async start(): Promise<void> {
    this.state = initialState();
    this.onChange(this.state);
    await this.api.reset();
  }

  async chooseSource(): Promise<void> {
    if (this.state.busy) return;
    this.set({ busy: "source" });
    try {
      const view = await this.api.chooseSource();
      if (!view) return; // Diálogo cancelado: se queda lo que había.
      this.set({
        source: view,
        sourceError: null,
        // Por defecto, todos los perfiles y los ajustes si los hay (como en la maqueta).
        selected: view.profiles.map((p) => p.id),
        settings: view.settings !== null,
        ...this.invalidate(),
      });
    } catch (e) {
      this.set({ source: null, sourceError: toWizardError(e), selected: [], ...this.invalidate() });
    } finally {
      this.set({ busy: null });
    }
  }

  async chooseDest(): Promise<void> {
    if (this.state.busy) return;
    this.set({ busy: "dest" });
    try {
      const view = await this.api.chooseDest();
      if (!view) return;
      this.set({ dest: view, destError: null, ...this.invalidate() });
    } catch (e) {
      this.set({ dest: null, destError: toWizardError(e), ...this.invalidate() });
    } finally {
      this.set({ busy: null });
    }
  }

  toggle(id: string): void {
    if (this.state.busy) return;
    const on = new Set(this.state.selected);
    if (on.has(id)) on.delete(id);
    else on.add(id);
    const order = this.state.source?.profiles.map((p) => p.id) ?? [];
    this.set({ selected: order.filter((x) => on.has(x)), ...this.invalidate() });
  }

  setAll(on: boolean): void {
    if (this.state.busy) return;
    this.set({
      selected: on ? (this.state.source?.profiles.map((p) => p.id) ?? []) : [],
      ...this.invalidate(),
    });
  }

  setSettings(on: boolean): void {
    if (this.state.busy) return;
    this.set({ settings: on && this.state.source?.settings != null, ...this.invalidate() });
  }

  /** Calcula un plan nuevo con la selección actual. No escribe nada. */
  async prepare(): Promise<void> {
    if (this.state.busy) return;
    this.set({ busy: "prepare", ...this.invalidate() });
    try {
      const plan = await this.api.prepare(this.state.selected, this.state.settings);
      this.set({ plan });
    } catch (e) {
      this.set({ planError: toWizardError(e) });
    } finally {
      this.set({ busy: null });
    }
  }

  async next(): Promise<void> {
    if (!this.canNext) return;
    switch (this.state.step) {
      case "origin":
        this.set({ step: "profiles" });
        break;
      case "profiles":
        this.set({ step: "review" });
        await this.prepare();
        break;
      case "review":
        this.set({ step: "confirm" });
        break;
    }
  }

  back(): void {
    if (this.state.busy) return;
    const prev: Partial<Record<Step, Step>> = {
      profiles: "origin",
      review: "profiles",
      confirm: "review",
    };
    const to = prev[this.state.step];
    if (to) this.set({ step: to });
  }

  /** Envía el plan revisado. Un segundo clic mientras se guarda no hace nada. */
  async confirm(): Promise<void> {
    const s = this.state;
    if (s.busy || s.step !== "confirm" || !s.plan || !s.plan.hasChanges) return;
    const token = s.plan.token;
    this.set({ busy: "apply", applyError: null, result: null });
    try {
      const result = await this.api.apply(token);
      this.set({ result, step: "result", plan: null });
    } catch (e) {
      const err = toWizardError(e);
      if (needsReview.includes(err.code)) {
        // El plan ya no vale: hay que revisarlo otra vez. No se reenvía nada.
        this.set({ step: "review", plan: null, planError: err });
      } else {
        this.set({ step: "result", plan: null, applyError: err });
      }
    } finally {
      this.set({ busy: null });
    }
  }

  /** Tras un fallo: volver a «Revisión» con un plan nuevo. */
  async reviewAgain(): Promise<void> {
    if (this.state.busy) return;
    this.set({ step: "review", applyError: null, result: null });
    await this.prepare();
  }

  /** Cierra el asistente. Antes de aplicar, anula el plan sin escribir. `false` si no se puede. */
  async close(): Promise<boolean> {
    if (!this.canCancel) return false;
    await this.api.reset().catch(() => {});
    this.state = initialState();
    this.onChange(this.state);
    return true;
  }

  /** Abre en Jugar el destino recién importado (lo vuelve a leer y lo recuerda). */
  async openInPlay(): Promise<LibraryChoice | null> {
    if (this.state.busy || !this.state.result) return null;
    this.set({ busy: "open" });
    try {
      return await this.api.openInPlay();
    } finally {
      this.set({ busy: null });
    }
  }
}
