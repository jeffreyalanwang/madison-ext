import React from "react"
import "./HoverActionInputField.css"

export function HoverActionInputField({
    children,
    ...inputFieldProps
}: React.DetailedHTMLProps<React.InputHTMLAttributes<HTMLInputElement>, HTMLInputElement>) {
    return <div className='container'>
        <input {...inputFieldProps} className='input-field' />
        <div className='action-container'>
            {children}
        </div>
    </div>
}