/**
 * A readonly array that maintains a unique ID for each item.
 *
 * Useful for React component keys.
 */

export class KeyedArray<T> {
    readonly entries: ReadonlyArray<readonly [string, T]>;
    private readonly nextId: number;

    constructor(...items: readonly T[]) {
        this.entries = items.map((item, i) => [i.toString(), item]);
        this.nextId = items.length;
    }

    get length(): number {
        return this.entries.length;
    }

    items(): IteratorObject<T, undefined, unknown> {
        return this.entries[Symbol.iterator]().map(([_key, item]) => item);
    }
    at(i: number): T | undefined {
        const entry = this.entries.at(i);
        return entry && entry[1];
    }

    /**
     * Add a new item to the end of the list, with the provided value.
     */
    concat(value: T): this {
        const toAdd = [this.nextId.toString(), value] as const
        const nextId = this.nextId + 1
        return {
            __proto__: Object.getPrototypeOf(this),
            ...this,
            nextId,
            entries: [...this.entries, toAdd],
        }
    }

    toSpliced(index: number, deleteCount: number): this {
        return {
            __proto__: Object.getPrototypeOf(this),
            ...this,
            entries: this.entries.toSpliced(index, deleteCount),
        }
    }

    replacing(index: number, value: T): this {
        const newEntry = [
            this.entries[index][0],
            value,
        ] as const
        return {
            __proto__: Object.getPrototypeOf(this),
            ...this,
            entries: this.entries.toSpliced(index, 1, newEntry),
        }
    }
}
