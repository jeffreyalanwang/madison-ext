import { KeyedArray } from "./KeyedArray"
import { MultiSelectState } from "./MultiSelectState"

export interface CollectionCoords<T> {
    readonly suite: T
    readonly component: T
    readonly architecture: T
}

export class FiltersState {
    readonly suite: MultiSelectState
    readonly component: MultiSelectState
    readonly architecture: MultiSelectState
    readonly packageNames = new KeyedArray('')
    readonly sourceAndBinary: boolean = false
    
    constructor(options: CollectionCoords<readonly string[]>) {
        this.suite = new MultiSelectState(options.suite)
        this.component = new MultiSelectState(options.component)
        this.architecture = new MultiSelectState(options.architecture)
    }

    /**
     * Used to check whether a request is submittable yet.
     */
    get allFiltersHaveValue(): boolean {
        return (
            [this.suite, this.component, this.architecture]
                .every(x => x.anySelected) &&
            this.packageNames.items().some(s => s.trim())
        )
    }

    withSuite(value: MultiSelectState): this {
        return {
            __proto__: Object.getPrototypeOf(this),
            ...this,
            suite: value,
        }
    }
    withComponent(value: MultiSelectState): this {
        return {
            __proto__: Object.getPrototypeOf(this),
            ...this,
            component: value,
        }
    }
    withArchitecture(value: MultiSelectState): this {
        return {
            __proto__: Object.getPrototypeOf(this),
            ...this,
            architecture: value,
        }
    }
    withPackageNames(value: KeyedArray<string>): this {
        return {
            __proto__: Object.getPrototypeOf(this),
            ...this,
            packageNames: value,
        }
    }
    withSourceAndBinary(value: boolean): this {
        return {
            __proto__: Object.getPrototypeOf(this),
            ...this,
            sourceAndBinary: value,
        }
    }

    /**
     * Return a copy without the package name at the provided index,
     * and also return the package name that was removed.
     * @param index 
     * @throws if index out of bounds.
     */
    splicePackageNameAt(index: number): [this, string] {
        const obj = {
            __proto__: Object.getPrototypeOf(this),
            ...this,
            packageNames: this.packageNames.toSpliced(index, 1),
        }
        const spliced = this.packageNames.at(index)
        if (spliced === undefined) throw `Index ${index} out of bounds: in ${this}`
        return [obj, spliced]
    }
}
