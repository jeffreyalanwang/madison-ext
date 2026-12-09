import "./App.css"
import { AppState } from "../state"
import { Inputs } from "./Inputs"
import { Hero } from "./Hero"
import { PackageDetailList } from "./PackageDetailList"
import { LoadingIndicator } from "./LoadingIndicator"
import { StateAndSetter } from "../state/StateAndSetter.ts"
import { Close } from "@material-symbols-svg/react"
import * as data from "../data/index.ts"
import { useState } from "react"
import { ABORT_SYMBOL, deduplicatingCallback, useSingleBy, useUpdatedRef } from "../data/behavior"

export function App() {
    const [state, setState] = useState(() => new AppState())
    const appStateRef = useUpdatedRef(state)
    
    const onSubmitRepositoryUrl = useSingleBy(() => deduplicatingCallback(async signal => {
        const appState = appStateRef.current
        const url = URL.parse(appState.repositoryUrl)
        if (!url) return

        setState(prev => prev.withStartedLoadingFilters())
        try {
            const loaded = await data.loadCollections(url, signal)
            setState(prev => prev.withLoadedFilters(loaded))
        } catch (e) {
            if (e === ABORT_SYMBOL) {
                console.debug("Canceled callback")
            } else {
                console.error(e)
                setState(prev => prev.withLoadedFiltersToNull())
            }
        }
    }))
    const onSearch = useSingleBy(() => deduplicatingCallback(async signal => {
        const appState = appStateRef.current
        const url = URL.parse(appState.repositoryUrl)
        const filters = appState.filters.value
        if (!url || !filters) return
        
        setState(prev => prev.withStartedLoadingSearchResults())
        try {
            const loaded = await data.query(url, filters, signal)
            setState(prev => prev.withLoadedSearchResults(loaded))
        } catch (e: any) {
            if (e === ABORT_SYMBOL) {
                console.debug("Canceled callback")
            } else {
                console.error(e)
                setState(prev => prev.withErrorMessage(e.toString()))
            }
        }
    }))

    const {
        errorMessage, 
        repositoryUrl, filters,
        searchResults,
    } = state
    return <div className='panes-container'>
        <section className="input">
            <Hero/>
            {errorMessage &&
                <div className='error'>
                    <span>{errorMessage}</span>
                    <button onClick={() => setState(state => state.withClearedErrorMessage())}>
                        <Close/>
                    </button>
                </div>
            }
            <Inputs
                repositoryUrl={StateAndSetter.child(
                    setState,
                    repositoryUrl,
                    (appState, repositoryUrl) => appState.withRepositoryUrl(repositoryUrl)
                )}
                filters={filters.map(value => StateAndSetter.child(
                    setState,
                    value,
                    (appState, filters) => appState.withUserChangedFiltersState(filters)
                ))}
                onSubmitRepositoryUrl={onSubmitRepositoryUrl}
                onSearch={onSearch}
            />
        </section>
        {(searchResults.loading || searchResults.value !== null) &&
            <section className="search-results">
                <LoadingIndicator enabled={searchResults.loading}/>
                {searchResults.value === null ||
                    <PackageDetailList
                        packages={searchResults.value}
                    />
                }
            </section>
        }
    </div>
}
