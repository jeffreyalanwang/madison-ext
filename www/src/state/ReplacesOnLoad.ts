/**
 * A value that may be loading, and continues having its old value until
 * the new value completes loading, but has a null value until the first
 * value is loaded.
 */
export class ReplacesOnLoad<T> {
    readonly loading: boolean = false
    readonly value: null | T = null

    withStartedLoading(): ReplacesOnLoad<T> {
        return {
            __proto__: ReplacesOnLoad.prototype,
            ...this,
            loading: true,
        }
    }

    withFinishedLoading(value: T): ReplacesOnLoad<T> {
        return {
            __proto__: ReplacesOnLoad.prototype,
            ...this,
            loading: false,
            value,
        }
    }

    withFinishedLoadingToNull(): ReplacesOnLoad<T> {
        return {
            __proto__: ReplacesOnLoad.prototype,
            ...this,
            loading: false,
            value: null,
        }
    }

    withJustSet(value: T): ReplacesOnLoad<T> {
        return {
            __proto__: ReplacesOnLoad.prototype,
            ...this,
            value,
        }
    }

    map<U>(transform: (value: T) => U): ReplacesOnLoad<U> {
        const value: U | null = this.value === null
            ? null
            : transform(this.value)
        const out: unknown = {
            __proto__: ReplacesOnLoad.prototype,
            ...this,
            value,
        }
        return out as ReplacesOnLoad<U>
    }
}
