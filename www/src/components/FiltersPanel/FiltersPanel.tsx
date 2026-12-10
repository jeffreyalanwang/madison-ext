import { StateAndSetter } from "../../state/StateAndSetter.ts"
import { FiltersState } from "../../state/FiltersState.ts"
import { CheckboxGroup } from "../CheckboxGroup"
import { TextFieldCollection } from "../TextFieldCollection"
import "./FiltersPanel.css"
import type { TextFieldCollectionInputEvents } from "../TextFieldCollection/TextFieldCollection.tsx"

interface FiltersPanelProps extends StateAndSetter<FiltersState>, TextFieldCollectionInputEvents {}

export function FiltersPanel({
    state: { sca, packageNames, sourceAndBinary },
    setState,
    getSuggestions,
}: FiltersPanelProps) {
    return <>
        <fieldset className="package-options">
            <legend>Find packages by name</legend>
            <TextFieldCollection
                {...StateAndSetter.child(
                    setState,
                    packageNames,
                    (p, c) => p.withPackageNames(c),
                )}
                placeholder='e.g. bash-completion'
                getSuggestions={getSuggestions}
            />
            <div>
                <input
                    type="checkbox" id="source-and-binary" name="source-and-binary"
                    checked={sourceAndBinary}
                    onChange={ev => setState(state => 
                        state.withSourceAndBinary(ev.target.checked)
                    )}
                    />
                <label htmlFor="source-and-binary">
                    Source and binary
                </label>
            </div>
        </fieldset>

        {sca !== null &&
            <div className='checkbox-groups'>
                <CheckboxGroup
                    groupName="Suite"
                    {...StateAndSetter.child(
                        setState,
                        sca.suite,
                        (p, c) => p.withSuite(c),
                    )}
                />
                <CheckboxGroup
                    groupName="Component"
                    {...StateAndSetter.child(
                        setState,
                        sca.component,
                        (p, c) => p.withComponent(c),
                    )}
                />
                <CheckboxGroup
                    groupName="Architecture"
                    {...StateAndSetter.child(
                        setState,
                        sca.architecture,
                        (p, c) => p.withArchitecture(c),
                    )}
                />
            </div>
        }
    </>
}