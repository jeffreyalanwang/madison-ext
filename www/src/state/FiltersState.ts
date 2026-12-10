import { KeyedArray } from "./KeyedArray"
import { MultiSelectState } from "./MultiSelectState"

export interface CollectionCoords<T> {
    readonly suite: T
    readonly component: T
    readonly architecture: T
}

export class FiltersState {
    readonly sca: CollectionCoords<MultiSelectState> | null
    readonly packageNames = new KeyedArray('')
    readonly sourceAndBinary: boolean = false
    
    constructor(options: CollectionCoords<readonly string[]> | null) {
        this.sca = options && {
            suite: new MultiSelectState(options.suite),
            component: new MultiSelectState(options.component),
            architecture: new MultiSelectState(options.architecture),
        }
    }

    /**
     * Used to check whether a request is submittable yet.
     */
    get allFiltersHaveValue(): boolean {
        return (
            (
                this.sca == null 
                || 
                [
                    this.sca.suite, 
                    this.sca.component, 
                    this.sca.architecture,
                ].every(x => 
                    x.anySelected
                )
            ) &&
            this.packageNames.items().some(s => s.trim())
        )
    }

    withSuite(value: MultiSelectState): this {
        return {
            __proto__: Object.getPrototypeOf(this),
            ...this,
            sca: {
                ...this.sca,
                suite: value
            },
        }
    }
    withComponent(value: MultiSelectState): this {
        return {
            __proto__: Object.getPrototypeOf(this),
            ...this,
            sca: {
                ...this.sca,
                component: value,
            }
        }
    }
    withArchitecture(value: MultiSelectState): this {
        return {
            __proto__: Object.getPrototypeOf(this),
            ...this,
            sca: {
                ...this.sca,
                architecture: value,
            }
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
