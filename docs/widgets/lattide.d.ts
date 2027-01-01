// Lattide widget API 2. Include this file in your TypeScript project with
// "jsx": "preserve" and "lib": ["ES2022"]. No imports are needed in the widget.
declare namespace JSX {
    interface Element { readonly __widgetNode: unique symbol }
    interface ElementChildrenAttribute { children: {} }
}

type WidgetSurface = "bar" | "popup" | "sidebar";
type WidgetSubscription = "system" | "services" | "desktop" | "media.info" | "media" | "visibility" | "tick";
type WidgetEvent = Exclude<WidgetSubscription,"media.info"> | "init" | "resume" | "render" | "click" | "middle" | "right"
    | "scroll_up" | "scroll_down" | "button" | "slider";
type WidgetAction = "none" | "popup" | "sidebar" | "toggle" | "launcher" | "center"
    | "overview" | "settings" | "shortcuts" | "toggle_effects" | "width"
    | "next_workspace" | "previous_workspace"
    | `workspace_${1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9}`;
type WidgetIcon = "clock" | "calendar" | "cpu" | "memory" | "volume" | "music"
    | "layers" | "window" | "activity" | "battery" | "cloud" | "star" | "terminal"
    | "settings" | "check" | "pin" | "skip-back" | "play" | "pause" | "skip-forward" | "wifi" | "bluetooth" | "speaker" | "headphones" | "mic" | "volume-x" | "search" | "chevron-down" | "chevron-right" | "refresh-cw" | "power" | "ellipsis";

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
    /** Local logical points. Anchors are offsets from the work area's left edge. */
    readonly screen: Readonly<{
        width: number; height: number; scalePercent: number;
        anchorStart: number; anchorEnd: number; panelWidth: number;
        popupMaxHeight: number; sidebarHeight: number;
    }>;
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
    /** Oldest first, at most 60 slots. Missing measurements are null. */
    readonly samples: readonly Readonly<{ timeMs: number; cpu: number | null; memory: number | null }>[];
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
    /** Supported NSH Tailwind utilities. Later classes win, explicit properties override classes. */
    class?: string;
    /** Conditional utilities applied after class, in object key order. */
    classList?: Readonly<Record<string, boolean>>;
    /** Unique among the immediate children of a keyed List. */
    rowKey?: string;
    tone?: "text" | "muted" | "primary" | "success" | "warning" | "danger" | "cover";
    fill?: "panel" | "raised" | "inset" | "accent" | "cover";
    /** Logical points, panels only. */
    width?: number;
    height?: number;
    minWidth?: number;
    maxWidth?: number;
    padding?: number;
    margin?: number;
    /** Per-axis spacing, 0–48 logical points. */
    paddingX?: number;
    paddingY?: number;
    marginX?: number;
    marginY?: number;
    clip?: boolean;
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
type WidgetContainerProps = WidgetStyle & { children?: WidgetChild };
type WidgetLayoutProps = WidgetContainerProps & {
    hoverFill?: WidgetStyle["fill"];
    focusWithinFill?: WidgetStyle["fill"];
};
type WidgetGroupProps = WidgetLayoutProps & {
    align?: "start" | "center" | "end" | "stretch";
    justify?: "start" | "center" | "end" | "between";
};
type WidgetTextProps = WidgetStyle & {
    /** Integer from 12 through 24 before desktop text scaling. */
    fontSize?: number;
    fontWeight?: 400 | 500 | 600 | 700;
    bind?: "mediaTime" | "mediaVolumeText";
    truncate?: boolean;
    children?: WidgetText;
};
/** With an icon, children supply the accessible name instead of visible text. */
type WidgetButtonProps = WidgetStyle & { id?: string; disabled?: boolean } & (
    { icon: WidgetIcon; children: WidgetText } |
    { icon?: never; children?: WidgetText }
) & (
    { action?: WidgetAction; onPress?: never } |
    { action?: never; onPress: () => void }
);

type WidgetSeries = WidgetStyle & { label:string; points: readonly (number | null)[] };
type WidgetChoice = WidgetStyle & { label: string; selected?: string | null; options: readonly {id:string; label:string; disabled?:boolean}[]; onChange: (id:string)=>void };
type WidgetLabeledGroup = WidgetContainerProps & { label:string };
interface WidgetUI {
    Sparkline(props: WidgetSeries):JSX.Element;
    LineChart(props: WidgetSeries):JSX.Element;
    BarChart(props: WidgetSeries):JSX.Element;
    Gauge(props: WidgetStyle & {label:string; value:number|null}):JSX.Element;
    Switch(props: WidgetStyle & {id:string; label:string; checked:boolean; disabled?:boolean; onChange:(checked:boolean)=>void}):JSX.Element;
    Select(props: WidgetChoice & {filterable?:boolean}):JSX.Element;
    Segmented(props: WidgetChoice):JSX.Element;
    Menu(props: WidgetLabeledGroup):JSX.Element;
    Popover(props: WidgetLabeledGroup):JSX.Element;
    Tooltip(props: WidgetLabeledGroup):JSX.Element;
    Reveal(props: WidgetContainerProps & { visible: boolean }): JSX.Element;
    Disclosure(props: WidgetLabeledGroup):JSX.Element;
    /** Locally filters direct children by text. Every row requires a unique rowKey. */
    SearchField(props: WidgetLabeledGroup):JSX.Element;
    /** Only at the root of popup or sidebar. Sidebar supports start and end. */
    Panel(props: { id: string; anchor?: "start" | "center" | "end"; children?: WidgetChild }): JSX.Element;
    /** Bind a bar root row to the current default output ID. Requires audio_control. */
    Row(props: WidgetGroupProps & { volumeWheel?: number }): JSX.Element;
    Column(props: WidgetGroupProps): JSX.Element;
    Grid(props: WidgetLayoutProps & { columns: number; minCell?: number }): JSX.Element;
    Wrap(props: WidgetGroupProps): JSX.Element;
    Stack(props: WidgetLayoutProps): JSX.Element;
    Scroll(props: WidgetLayoutProps & { height: number }): JSX.Element;
    /** Host-owned, read-only grouped service rows. Selection and search stay local. */
    VirtualList(props: WidgetStyle & { model: ServiceDomain; height: number; label: string; filterable?: boolean }): JSX.Element;
    List(props: WidgetGroupProps & { keyed?: boolean }): JSX.Element;
    Label(props: WidgetTextProps): JSX.Element;
    Heading(props: WidgetTextProps): JSX.Element;
    /** Panel only. A declared PNG or JPEG under assets/. */
    Image(props: WidgetStyle & { src: string; alt: string }): JSX.Element;
    Badge(props: WidgetStyle & { children: WidgetText }): JSX.Element;
    StatusDot(props: WidgetStyle & { children: WidgetText }): JSX.Element;
    /** Panel only. Uses the current media artwork or a fallback icon. */
    Cover(props: WidgetStyle): JSX.Element;
    /** Panel only. Integer 0–100. Commits once at the end of the gesture. */
    Slider(props: WidgetStyle & { id: string; label: string; value: number } & ({ bind?: "mediaProgress" | "mediaVolume"; target?: never } | { target: number; bind?: never; volumeWheel?: number }) & (
        { disabled?: boolean; onChange: (value: number) => void } |
        { disabled: true; onChange?: never }
    )): JSX.Element;
    /** Choose an action or a synchronous callback. */
    Button(props: WidgetButtonProps): JSX.Element;
    Divider(props: WidgetStyle): JSX.Element;
    Icon(props: WidgetStyle & { name: WidgetIcon }): JSX.Element;
    /** Integer from 0 through 100. Omit or pass null to use data.percent. */
    Progress(props: WidgetStyle & { bind?: "mediaProgress"; value?: number | null }): JSX.Element;
}
