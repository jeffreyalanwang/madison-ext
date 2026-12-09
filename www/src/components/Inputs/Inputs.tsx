import { ReplacesOnLoad } from "../../state/ReplacesOnLoad.ts"
import { FiltersState } from "../../state/FiltersState.ts"
import { LoadingIndicator } from "../LoadingIndicator"
import { ChevronRight, Search } from "@material-symbols-svg/react"
import { StateAndSetter } from "../../state/StateAndSetter.ts"
import { FiltersPanel } from "../FiltersPanel"
import { IconButton } from '../IconButton'
import "./Inputs.css"
import { suggestPackageName } from "../../data/index.ts"
import { useCallback } from "react"
import { useUpdatedRef } from "../../data/behavior.ts"

export interface InputsSubmitEvents {
    onSubmitRepositoryUrl: () => void
    onSearch: () => void
}

interface InputsProps extends InputsSubmitEvents {
    readonly repositoryUrl: StateAndSetter<string>
    readonly filters: ReplacesOnLoad<StateAndSetter<FiltersState>>
}

function shouldAllowSearch(filters: ReplacesOnLoad<StateAndSetter<FiltersState>>) {
    if (filters.loading || filters.value === null) return false
    return filters.value.state.allFiltersHaveValue
}

export function Inputs({
   repositoryUrl, onSubmitRepositoryUrl,
   filters, onSearch,
}: InputsProps) {
    const shouldAllowSubmitRepositoryUrl = repositoryUrl.state.trim().length > 0
    const getSuggestions = async (i: number, signal: AbortSignal) => {
        const url = URL.parse(repositoryUrl.state)
        const take_filters = !filters.loading && filters.value?.state
        if (!url || !take_filters) return []
        return suggestPackageName(url, i, take_filters, signal)
    }

    return (
        <>
            <fieldset className='repository'>
                <legend>Repository</legend>
                <form onSubmit={e => {
                    e.preventDefault()
                    if (shouldAllowSubmitRepositoryUrl) onSubmitRepositoryUrl()
                }}>
                    <label className='repository-url-input-container'>
                        <span>URL:</span>
                        <input
                            value={repositoryUrl.state}
                            onChange={ev => repositoryUrl.setState(ev.target.value)}
                            type="url"
                            placeholder="e.g. https://deb.debian.org/debian/"
                        />
                        {shouldAllowSubmitRepositoryUrl &&
                            <IconButton type="submit">
                                <ChevronRight/>
                            </IconButton>
                        }
                    </label>
                </form>
            </fieldset>
            {(filters.loading || filters.value !== null) &&
                <fieldset className='filters'>
                    <legend>Filters</legend>
                    <LoadingIndicator enabled={filters.loading} />
                    {filters.value && 
                        <FiltersPanel 
                            {...filters.value} 
                            getSuggestions={getSuggestions}
                        />
                    }
                </fieldset>
            }
            {shouldAllowSearch(filters) &&
                <button onClick={onSearch}>
                    <Search/>
                </button>
            }
        </>
    )
}