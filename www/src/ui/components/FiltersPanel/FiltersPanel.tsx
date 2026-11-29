import { StateAndSetter } from "../../state/StateAndSetter.ts"
import { FiltersState } from "../../state/FiltersState.ts"
import { CheckboxGroup } from "../CheckboxGroup"
import { TextFieldCollection } from "../TextFieldCollection"
import "./FiltersPanel.css"

export function FiltersPanel({
    state: { matchPackages, matchAny, collectionFilters },
    setState,
}: StateAndSetter<FiltersState>) {
    return <div className='filters-panel-items'>
        <div className='string-query'>
            <div className='radio-expands-options'>
                <input
                    type="radio" name="match-type" id='match-type-radio-packages'
                    checked={matchPackages !== null}
                    onChange={ev => {
                        if (ev.target.checked) setState(state =>
                            state.withMatchPackages(),
                        )
                    }}
                />
                <label htmlFor='match-type-radio-packages'>
                    Find packages by name
                </label>
                {matchPackages === null || <div className='expanded-options'>
                    <TextFieldCollection
                        {...StateAndSetter.child(
                            setState,
                            matchPackages,
                            (p, c) => p.withMatchPackages(c),
                        )}
                        placeholder='e.g. bash-completion'
                    />
                </div>}
            </div>
            <div className='radio-expands-options'>
                <input
                    type="radio" name="match-type" id='match-type-radio-any'
                    checked={matchAny !== null}
                    onChange={ev => {
                        if (ev.target.checked) setState(state =>
                            state.withMatchAny(),
                        )
                    }}
                />
                <label htmlFor='match-type-radio-any'>
                    Search package attributes
                </label>
                {matchAny === null ||
                    <input
                        className='expanded-options match-any-input-text'
                        placeholder='e.g. 0install-solver_2.18-1.dsc'
                        type="text"
                        value={matchAny}
                        onChange={ev => setState(state =>
                            state.withMatchAny(ev.target.value)
                        )}
                    />
                }
            </div>
        </div>

        <div className='checkbox-groups'>
            {collectionFilters.map((filter, i) =>
                <CheckboxGroup
                    key={filter.groupName}
                    {...StateAndSetter.child(
                        setState,
                        filter,
                        (p, c) => p.withCollectionFilter(i, c),
                    )}
                />
            )}
        </div>
    </div>
}