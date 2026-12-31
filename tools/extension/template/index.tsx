export default function Clock({ data, surface, ui: { Label, Heading } }: WidgetContext) {
    return surface === "bar"
        ? <Label>{data.clock}</Label>
        : <Heading>{data.clock}</Heading>
}
