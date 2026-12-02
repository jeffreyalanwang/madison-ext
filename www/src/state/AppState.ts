import { FiltersState, type CollectionCoords } from "./FiltersState.ts"
import { ReplacesOnLoad } from "./ReplacesOnLoad.ts"

const BAD_URL_MESSAGE = "This URL doesn't point to a valid APT repository."

function prependTime(message: string, time: Date) {
    return `[${time.toLocaleTimeString()}] ${message}`
}

/**
 * State of the App on the UI thread.
 */
export class AppState {
    readonly errorMessage: null | string = null
    readonly repositoryUrl: string = ''
    readonly filters = new ReplacesOnLoad<FiltersState>()
    readonly searchResults = new ReplacesOnLoad<readonly Record<string, any>[]>()

    /**
     * Copy the entire object with a new value for the error message.
     * @param message
     * @param time Optional.
     */
    withErrorMessage(message: string, time: Date = new Date()): this {
        return {
            __proto__: Object.getPrototypeOf(this),
            ...this,
            errorMessage: prependTime(message, time),
        }
    }

    withClearedErrorMessage() {
        return {
            __proto__: Object.getPrototypeOf(this),
            ...this,
            errorMessage: null,
        }
    }

    withRepositoryUrl(url: string) {
        return {
            __proto__: Object.getPrototypeOf(this),
            ...this,
            repositoryUrl: url,
        }
    }

    withStartedLoadingFilters() {
        return {
            __proto__: AppState.prototype,
            ...this,
            errorMessage: this.errorMessage === BAD_URL_MESSAGE ? null : this.errorMessage,
            filters: this.filters.withStartedLoading(),
        }
    }

    withLoadedFiltersToNull() {
        return {
            __proto__: AppState.prototype,
            ...this,
            errorMessage: BAD_URL_MESSAGE,
            filters: this.filters.withFinishedLoadingToNull(),
        }
    }

    withLoadedFilters(collections: CollectionCoords<string[]>) {
        return {
            __proto__: AppState.prototype,
            ...this,
            filters: this.filters.withFinishedLoading(new FiltersState(collections)),
        }
    }

    withUserChangedFiltersState(filtersState: FiltersState) {
        return {
            __proto__: AppState.prototype,
            ...this,
            filters: this.filters.withJustSet(filtersState),
        }
    }

    withStartedLoadingSearchResults() {
        return {
            __proto__: AppState.prototype,
            ...this,
            searchResults: this.searchResults.withStartedLoading(),
        }
    }

    withLoadedSearchResults(searchResults: readonly Record<string, any>[]) {
        return {
            __proto__: AppState.prototype,
            ...this,
            searchResults: this.searchResults.withFinishedLoading(searchResults),
        }
    }
}
