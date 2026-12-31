// Lattide widget API 2. Include this file in your TypeScript project with
// "jsx": "preserve" and "lib": ["ES2022"]. No imports are needed in the widget.
declare namespace JSX {
    interface Element { readonly __widgetNode: unique symbol }
    interface ElementChildrenAttribute { children: {} }
}

type WidgetSurface = "bar" | "popup" | "sidebar";
type WidgetSubscription = "services" | "desktop" | "media" | "visibility" | "tick";
type WidgetEvent = WidgetSubscription | "init" | "resume" | "render" | "click" | "middle" | "right"
    | "scroll_up" | "scroll_down" | "button" | "slider";
type WidgetAction = "none" | "popup" | "sidebar" | "toggle" | "launcher" | "center"
    | "overview" | "settings" | "shortcuts" | "toggle_effects" | "width"
    | "next_workspace" | "previous_workspace"
    | `workspace_${1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9}`;
type WidgetIcon = "clock" | "calendar" | "cpu" | "memory" | "volume" | "music"
    | "layers" | "window" | "activity" | "battery" | "cloud" | "star" | "terminal"
    | "settings" | "check" | "pin" | "skip-back" | "play" | "pause" | "skip-forward";

interface WidgetDesktop {
    readonly workspaces: readonly Readonly<{
        index: number; name: string; windows: number; current: boolean;
    }>[];
    readonly active: Readonly<{
        column: number | null; row: number | null; rows: number; tabbed: boolean;
        expanded: boolean; floating: boolean; minimized: boolean;
    }> | null;
    readonly paused: boolean;
}

interface WidgetMediaResult {
    readonly command: "previous" | "toggle" | "next" | Readonly<{ seek: number }> | Readonly<{ volume: number }>;
    /** Accepted means the OS accepted the request. Read player for the effective value. */
    readonly status: "accepted" | "rejected" | "stale" | "unavailable" | "failed" | "busy" | "superseded" | "timeout";
}

interface WidgetPlayer {
    readonly title: string;
    readonly artist: string;
    readonly playing: boolean;
    readonly canPrevious: boolean;
    readonly canToggle: boolean;
    readonly canNext: boolean;
    readonly canSeek: boolean;
    /** Current application session percent, null without media_volume or a unique match. */
    readonly volume: number | null;
    readonly volumeStatus: "ready" | "inactive" | "ambiguous" | "unavailable" | null;
    /** Whether this session is on the default multimedia output. */
    readonly defaultOutput: boolean | null;
    readonly positionMs: number | null;
    readonly durationMs: number | null;
}

type ServiceDomain = "audio" | "network" | "bluetooth" | "power";
interface ServiceDevice {
    /** Ephemeral within a live snapshot. Never persist or infer from array position. */
    readonly id: number;
    readonly kind: "output" | "session" | "profile" | "wifi" | "bluetooth" | "radio" | "battery" | "mains";
    readonly name: string;
    readonly output: number | null;
    readonly primary: boolean;
    readonly active: boolean | null;
    readonly level: number | null;
    readonly muted: boolean | null;
    readonly charging: boolean | null;
    readonly remainingMinutes: number | null;
}
interface DesktopService {
    readonly domain: ServiceDomain;
    readonly status: "loading" | "ready" | "partial" | "unavailable" | "stale";
    readonly items: readonly ServiceDevice[];
}
type ServiceSettings = "bluetoothSettings" | "networkSettings" | "soundSettings";
type ServiceCommand = ServiceSettings | { readonly output: number } | { readonly level: readonly [number, number] }
    | { readonly mute: readonly [number, boolean] } | { readonly connect: number } | { readonly disconnect: number };
interface ServiceReceipt {
    readonly command: ServiceCommand;
    readonly outcome: "pending" | "applied" | "opened" | "failed" | "stale";
}

/** Snapshot supplied by the desktop. Unavailable fields can be empty. */
interface WidgetData {
    /** Studio and CLI use sample data. */
    preview: boolean;
    slider: Readonly<{ id: string; value: number }> | null;
    name: string;
    value: string;
    detail: string;
    percent: number | null;
    status: string;
    script: string;
    panel: "popup" | "sidebar" | null;
    state: boolean;
    /** Requires desktop. Position and workspace indices start at one. */
    desktop: WidgetDesktop | null;
    workspace: number;
    windows: number;
    clock: string;
    time: string;
    date: string;
    cpu: string;
    memory: string;
    title: string;
    volume: string;
    build: string;
    media: string;
    /** Requires media. Null when no playing or paused session is available. */
    player: WidgetPlayer | null;
    /** Latest private result for this instance. Clears after three seconds. */
    mediaResult: WidgetMediaResult | null;
    readonly services: readonly DesktopService[];
    readonly serviceResult: ServiceReceipt | null;
    event: WidgetEvent;
    button: number;
    buttonId: string | null;
}

/**
 * Default export of index.tsx is a synchronous function receiving this object.
 * Example with WidgetContext<{count?: number}>:
 *   const { Button } = ui
 *   state.count ??= 0
 *   return <Button onPress={() => { state.count = (state.count ?? 0) + 1 }}>
 *     Clicks: {state.count}
 *   </Button>
 */
interface WidgetContext<
    State extends object = Record<string, unknown>,
    Settings extends object = Record<string, string | number | boolean | undefined>
> {
    readonly ui: Readonly<WidgetUI>;
    readonly data: Readonly<WidgetData>;
    /** Resolved per-instance settings from [[settings]]. The second
     * generic parameter describes their keys, e.g. WidgetContext<{}, {target: number}>.
     * Changes refresh the views without replacing the shared state. */
    readonly settings: Readonly<Settings>;
    /** Shared JSON object, initially empty, up to 4096 UTF-8 bytes per widget.
     * Only the event source commits changes. Keep render passes pure. */
    readonly state: State;
    /** "render" refreshes the view without dispatching the gesture again. */
    readonly event: WidgetEvent;
    /** One-based button in depth-first display order, otherwise zero. */
    readonly button: number;
    readonly slider: WidgetData["slider"];
    readonly buttonId: string | null;
    /** The view currently being rendered. */
    readonly surface: WidgetSurface;
    /** Declare automatic events in the bar view on each render. No call
     * defaults to tick. An empty call disables all automatic events. */
    subscribe(...events: WidgetSubscription[]): void;
    /** Request one allowed action during a gesture. Requires local authorization. */
    request(action: WidgetAction): void;
    /** Toggle a named panel of this instance. Requires a gesture and actions. */
    togglePanel(id: string): void;
    /** One gesture may request one action. Requires media and media_control. */
    controlMedia(command: "previous" | "toggle" | "next"): void;
    /** Only in Slider.onChange with the original percent. Volume also requires media_volume. */
    controlMedia(command: "seek" | "volume", value: number): void;
    /** Only with the matching read and control permissions. Use live row IDs. */
    controlService(command: ServiceSettings): void;
    controlService(command: "output" | "connect" | "disconnect", id: number): void;
    controlService(command: "mute", id: number, muted: boolean): void;
    /** Only in Slider.onChange, with the original gesture value. */
    controlService(command: "level", id: number, percent: number): void;
}

interface WidgetStyle {
    /** Integer from 0 through 16. */
    gap?: number;
    /** Integer from 0 through 18. */
    radius?: number;
    /** Six hexadecimal digits after #. */
    foreground?: `#${string}`;
    /** Six hexadecimal digits after #. */
    background?: `#${string}`;
}
type WidgetChild = JSX.Element | boolean | null | undefined | readonly WidgetChild[];
type WidgetText = string | number | null | undefined | boolean | readonly WidgetText[];
type WidgetGroupProps = WidgetStyle & { children?: WidgetChild };
type WidgetTextProps = WidgetStyle & { truncate?: boolean; children?: WidgetText };
/** With an icon, children supply the accessible name instead of visible text. */
type WidgetButtonProps = WidgetStyle & { id?: string } & (
    { icon: WidgetIcon; children: WidgetText } |
    { icon?: never; children?: WidgetText }
) & (
    { action?: WidgetAction; onPress?: never } |
    { action?: never; onPress: () => void }
);

interface WidgetUI {
    /** Only at the root of popup or sidebar. Sidebar supports start and end. */
    Panel(props: { id: string; anchor?: "start" | "center" | "end"; children?: WidgetChild }): JSX.Element;
    Row(props: WidgetGroupProps): JSX.Element;
    Column(props: WidgetGroupProps): JSX.Element;
    List(props: WidgetGroupProps): JSX.Element;
    Label(props: WidgetTextProps): JSX.Element;
    Heading(props: WidgetTextProps): JSX.Element;
    /** Panel only. Uses the current media artwork or a fallback icon. */
    Cover(props: WidgetStyle): JSX.Element;
    /** Panel only. Integer 0–100. Commits once at the end of the gesture. */
    Slider(props: WidgetStyle & { id: string; label: string; value: number } & (
        { disabled?: boolean; onChange: (value: number) => void } |
        { disabled: true; onChange?: never }
    )): JSX.Element;
    /** Choose an action or a synchronous callback. */
    Button(props: WidgetButtonProps): JSX.Element;
    Divider(props: WidgetStyle): JSX.Element;
    Icon(props: WidgetStyle & { name: WidgetIcon }): JSX.Element;
    /** Integer from 0 through 100. Omit or pass null to use data.percent. */
    Progress(props: WidgetStyle & { value?: number | null }): JSX.Element;
}
