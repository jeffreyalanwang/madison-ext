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
     * Copies an array and removes elements while, if necessary, inserting new elements in their place, returning the remaining elements.
     * @param start The zero-based location in the array from which to start removing elements.
     * @param deleteCount The number of elements to remove.
     * @param items Elements to insert into the copied array in place of the deleted elements.
     * @returns A copy of the original array with the remaining elements.
     */
    toSpliced(start: number, deleteCount: number, ...items: T[]): this {
        let nextId = this.nextId;
        const toAdd = items.map(item => [(nextId++).toString(), item] as const);
        return {
            __proto__: Object.getPrototypeOf(this),
            ...this,
            nextId: nextId,
            entries: this.entries.toSpliced(start, deleteCount, ...toAdd),
        };
    }
}
