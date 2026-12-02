export class MultiSelectState {
    readonly map: ReadonlyMap<string, boolean>;

    constructor(keys: readonly string[]) {
        this.map = new Map(keys.map(x => [x, false]));
    }

    get selected(): string[] {
        return this.map.entries()
            .filter(([_key, selected]) => selected)
            .map(([key, _selected]) => key)
            .toArray();
    }

    get anySelected(): boolean {
        return this.map.values()
            .some(x => x)
    }

    with(key: string, value: boolean): MultiSelectState {
        return {
            __proto__: Object.getPrototypeOf(this),
            ...this,
            map: new Map(this.map).set(key, value),
        };
    }
}
