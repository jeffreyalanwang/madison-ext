import { ReplacesOnLoad } from "../../state/ReplacesOnLoad.ts"
import { FiltersState } from "../../state/FiltersState.ts"
import { LoadingIndicator } from "../LoadingIndicator"
import { ChevronRight, Search } from "@material-symbols-svg/react"
import { StateAndSetter } from "../../state/StateAndSetter.ts"
import { FiltersPanel } from "../FiltersPanel"
import { IconButton } from '../IconButton'
import "./Inputs.css"

export interface InputsSubmitEvents {
    onSubmitRepositoryUrl: () => void
    onSearch: () => void
}

interface InputsProps extends InputsSubmitEvents {
    readonly repositoryUrl: StateAndSetter<string>
    readonly filters: ReplacesOnLoad<StateAndSetter<FiltersState>>
}

function shouldAllowSearch(loading: boolean, value: FiltersState | null) {
    if (loading) return false
    if (value === null) return false

    const { matchAny, matchPackages, collectionFilters } = value

    // Specify matchAny or matchPackages
    if (!matchAny && (!matchPackages ||
        matchPackages.filter(x => x.trim()).length === 0
    )) return false

    // Ensure at no checkbox group is entirely unchecked
    for (const { checkboxSelections } of collectionFilters) {
        if (checkboxSelections.values().every(selected => !selected)) return false
    }

    return true
}

export function Inputs({
   repositoryUrl, onSubmitRepositoryUrl,
   filters, onSearch,
}: InputsProps) {
    const shouldAllowSubmitRepositoryUrl = repositoryUrl.state.trim().length > 0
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
                    {filters.value && <FiltersPanel {...filters.value} />}
                </fieldset>
            }
            {shouldAllowSearch(filters.loading, filters.value && filters.value.state) &&
                <button onClick={onSearch}>
                    <Search/>
                </button>
            }
        </>
    )
}
