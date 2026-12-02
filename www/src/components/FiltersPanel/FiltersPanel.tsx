import { StateAndSetter } from "../../state/StateAndSetter.ts"
import { FiltersState } from "../../state/FiltersState.ts"
import { CheckboxGroup } from "../CheckboxGroup"
import { TextFieldCollection } from "../TextFieldCollection"
import "./FiltersPanel.css"
import type { TextFieldCollectionInputEvents } from "../TextFieldCollection/TextFieldCollection.tsx"

interface FiltersPanelProps extends StateAndSetter<FiltersState>, TextFieldCollectionInputEvents {}

export function FiltersPanel({
    state: { 
        suite, component, architecture,
        packageNames, sourceAndBinary,
    },
    setState,
    getSuggestions
}: FiltersPanelProps) {
    return <div className='filters-panel-items'>
        <div className='package-options'>
            <p>Find packages by name</p>
            <div className='expanded-options'>
                <TextFieldCollection
                    {...StateAndSetter.child(
                        setState,
                        packageNames,
                        (p, c) => p.withPackageNames(c),
                    )}
                    placeholder='e.g. bash-completion'
                    getSuggestions={getSuggestions}
                />
            </div>

            <label>
                <input
                    type="checkbox" name="source-and-binary"
                    checked={sourceAndBinary}
                    onChange={ev => setState(state => 
                        state.withSourceAndBinary(ev.target.checked)
                    )}
                />
                Source and binary
            </label>
        </div>

        <div className='checkbox-groups'>
            <CheckboxGroup
                groupName="Suite"
                {...StateAndSetter.child(
                    setState,
                    suite,
                    (p, c) => p.withSuite(c),
                )}
            />
            <CheckboxGroup
                groupName="Component"
                {...StateAndSetter.child(
                    setState,
                    component,
                    (p, c) => p.withComponent(c),
                )}
            />
            <CheckboxGroup
                groupName="Architecture"
                {...StateAndSetter.child(
                    setState,
                    architecture,
                    (p, c) => p.withArchitecture(c),
                )}
            />
        </div>
    </div>
}