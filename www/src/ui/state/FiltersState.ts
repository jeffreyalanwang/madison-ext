import type { AptCollectionIdentifier } from "../../aptRepositoryService/types"
import { CheckboxGroupUiState } from "./CheckboxGroupUiState.ts"

/**
 * `matchPackages` and `matchAny` are mutually exclusive.
 */
export class FiltersState {
    private readonly collections: readonly AptCollectionIdentifier[] // still enumerable

    readonly matchPackages: readonly string[] | null = ['']
    readonly matchAny: string | null = null
    readonly collectionFilters: readonly CheckboxGroupUiState[]

    /**
     * Filter the collection records to only those we want the user to
     * see a checkbox group for. Thus, `collectionFilters` constructor/matcher
     * must only be exposed to the result of this function.
     * @param obj
     * @private
     */
    private static filteredEntries(obj: AptCollectionIdentifier) {
        const copy: Partial<AptCollectionIdentifier> = { ...obj }
        delete copy.repoDirectoryUrl
        delete copy.indexFileUrl
        return copy
    }

    constructor(collections: AptCollectionIdentifier[]) {
        this.collections = collections
        this.collectionFilters = CheckboxGroupUiState.createList(
            collections.map(FiltersState.filteredEntries)
        )
    }

    /**
     * Filter the collections to only those that match each of
     * the `collectionFilters` in `this`.
     */
    get filteredCollections(): readonly AptCollectionIdentifier[] {
        let out = this.collections
        for (const collectionFilter of this.collectionFilters) {
            out = out.filter(collection => {
                const filtered = FiltersState.filteredEntries(collection)
                return collectionFilter.matches(filtered)
            })
        }
        return out
    }

    withMatchAny(matchAny: string = ''): FiltersState {
        return {
            __proto__: FiltersState.prototype,
            ...this,
            matchAny,
            matchPackages: null,
        }
    }

    withMatchPackages(matchPackages: readonly string[] = ['']): FiltersState {
        return {
            __proto__: FiltersState.prototype,
            ...this,
            matchPackages,
            matchAny: null,
        }
    }

    withCollectionFilter(index: number, filter: CheckboxGroupUiState): FiltersState {
        return {
            __proto__: FiltersState.prototype,
            ...this,
            collectionFilters: this.collectionFilters.toSpliced(index, 1, filter)
        }
    }
}
