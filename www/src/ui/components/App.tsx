import "./App.css"
import { AppState } from "../state"
import { Inputs, type InputsSubmitEvents } from "./Inputs"
import { Hero } from "./Hero"
import { PackageDetailList } from "./PackageDetailList"
import { LoadingIndicator } from "./LoadingIndicator"
import { StateAndSetter } from "../state/StateAndSetter.ts"
import { Close } from "@material-symbols-svg/react"

export function App({
    state: { errorMessage, repositoryUrl, filters, searchResults },
    setState,
    onSubmitRepositoryUrl,
    onSearch,
}: StateAndSetter<AppState> & InputsSubmitEvents) {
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
