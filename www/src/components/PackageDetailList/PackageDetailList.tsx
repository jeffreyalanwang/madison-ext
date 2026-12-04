import { useMemo } from "react"
import { type Package } from "../../state/AppState"
import "./PackageDetailList.css"

function packageToData(obj: Package) {
    const { Package: title, ...rest } = obj
    return [title, Object.entries(rest)] as const
}

function Package({ pkg }: { pkg: Package }) {
    const [title, details] = useMemo(() => packageToData(pkg), [pkg])
    const detailItems = details.map(([key, value]) => (
        <div key={key}>
            <b>{key}</b>: {(value === undefined || typeof value === "string") ? value
                : <table>
                    {value.map((row, rowIndex) =>
                        <tr key={rowIndex}>
                            {row.map((item, colIndex) =>
                                <td key={colIndex}>
                                    <span>{item}</span>
                                </td>
                            )}
                        </tr>
                    )}
                </table>
        }
        </div>
    ))
    return (
        <section className="package-detail">
            <h1>{title}</h1>
            {detailItems}
        </section>
    )
}

export function PackageDetailList({ packages }: { packages: readonly Package[] }) {
    return (
        <div className="package-detail-list">
            {packages.length === 0 &&
                <small id="no-packages-placeholder">
                    No packages
                </small>
            }
            {packages.map((pkg, i) => (
                <Package
                    pkg={pkg}
                    key={i}
                />
            ))}
        </div>
    )
}
