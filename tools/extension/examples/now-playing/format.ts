export function elapsed(ms: number) {
    const total = Math.floor(ms / 1000)
    const hours = Math.floor(total / 3600)
    const minutes = String(Math.floor(total / 60) % 60)
    const seconds = String(total % 60).padStart(2, "0")
    return (hours ? hours + ":" + minutes.padStart(2, "0") : minutes) + ":" + seconds
}

export function compact(title: string) {
    const chars = Array.from(title)
    return chars.length > 14 ? chars.slice(0, 13).join("") + "…" : title
}
