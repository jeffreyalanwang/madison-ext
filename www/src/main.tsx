import { type RefObject, StrictMode, useEffect, useRef, useState } from "react"
import { createRoot } from "react-dom/client"
import { DevSupportWrapper } from "../dev/react_buddy"
import { AptRepositoryWorker } from "./aptRepositoryService"
import { AppState } from "./ui/state"
import type { SearchQuery } from "./aptRepositoryService/types"
import type { FiltersState } from "./ui/state/FiltersState.ts"
import type { InputsSubmitEvents } from "./ui/components/Inputs"
import { App } from "./ui/components"
import "./ui/styles/index.css"

/**
 * Functionally an immutable equivalent of useState.
 * @param factory Runs exactly once.
 */
function useSingleBy<T>(factory: () => T): T {
    const ref = useRef<T | undefined>(undefined)

    // oxlint-disable-next-line react/refs
    if (!ref.current) {
        ref.current = factory()
    }

    // oxlint-disable-next-line react/refs
    return ref.current
}

function useUpdatedRef<T>(value: T): RefObject<T> {
    const ref = useRef(value)
    useEffect(() => {
        ref.current = value
    }, [value])
    return ref
}

function castToWritableArray<T>(array: readonly T[]): T[] {
    return array as any
}

function stateToSearchQuery({
    filteredCollections,
    matchAny,
    matchPackages,
}: FiltersState): SearchQuery {
    return {
        collections: castToWritableArray(filteredCollections),
        matchAny: matchAny ?? undefined,
        matchPackages: matchPackages ? castToWritableArray(matchPackages) : undefined,
    }
}

export function RunApp() {
    const [appState, setAppState] = useState(() => new AppState())
    const appStateRef = useUpdatedRef(appState)

    const clientEvents: InputsSubmitEvents = useSingleBy(() => {
        // No reason to terminate the worker, allow browser to do this on tab close
        // or even garbage collection if React is somehow reloaded within page lifecycle
        const worker = new AptRepositoryWorker(
            m => setAppState(value => {
                if (m.loadedCollections !== undefined) {
                    value = m.loadedCollections === null
                        ? value.withLoadedRepositoryCollectionsToNull()
                        : value.withLoadedRepositoryCollections(m.loadedCollections)
                }
                if (m.searchResults !== undefined) {
                    value = value.withLoadedSearchResults(m.searchResults)
                }
                return value
            }),
            errorMessage => setAppState(prev =>
                prev.withErrorMessage(errorMessage),
            ),
        )
        return {
            onSubmitRepositoryUrl: () => {
                setAppState(prev => prev.withStartedLoadingRepositoryCollections())
                worker.postMessage({ setRepositoryUrl: appStateRef.current.repositoryUrl })
            },
            onSearch: () => {
                if (appStateRef.current.filters.value === null) return
                setAppState(prev => prev.withStartedLoadingSearchResults())
                worker.postMessage({ search: stateToSearchQuery(appStateRef.current.filters.value) })
            },
        }
    })

    return <App
        state={appState}
        setState={setAppState}
        {...clientEvents}
    />
}

createRoot(
    document.getElementById("root")!
).render(
    <StrictMode>
        <DevSupportWrapper>
            <RunApp/>
        </DevSupportWrapper>
    </StrictMode>
)
